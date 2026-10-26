# DURUM — nerede kaldık (2026-10-25)

**Yeni oturuma yazılacak tek cümle:** «`docs/DURUM.md`'yi oku ve "Sıradaki adımlar"daki ilk
bitmemiş işten devam et.» `.claude/CLAUDE.md` `AGENTS.md`'yi kendiliğinden yükler.
Okuma sırası: **AGENTS.md** (kurallar, katmanlar, 7 değişmez) → **bu dosya** →
**SLINT_GECIS.md** (`slint-gecis` dalında süren arayüz geçişi) → **tools/README.md** (doğrulama)
→ **avare.md** (paralel agent'lara verilebilecek açık işler).

`docs/` yalnızca bu dört dosyayı tutar. 2026-10-25'te belgeler bir kez temizlendi: biten
aşamaların anlatısı, `RUST_GECIS.md` (bütün aşamaları bitti) ve `SLINT_YAKINLIK.md` (dalı
birleşti) silindi; eski halleri `git log`'da. Biten işin anlatısı burada **tek satır**,
ayrıntısı commit mesajında ve testlerde.

## Tek paragrafta

Python/PySide6 PDF nesne düzenleyicisinin (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`, ~8.075 satır)
Rust'a yeniden yazımı. **Bütün aşamalar (A0–A5, B0–B8) bitti**: Qt'siz çekirdek Python'la
karşılaştırma betikleriyle birebir doğrulandı; `lopdf` nesne modeli, belge katmanı, PDFium
render, `egui` arayüzü (paneller, düzenleme, pano, ayarlar, yazdırma, resim belgesi, sekmeler,
View/Edit kipi, arama) ve taşınabilir dağıtım klasörü var. Şimdi **`slint-gecis` dalında arayüz
egui'den Slint'e taşınıyor** (`docs/SLINT_GECIS.md`); `main` egui ile çalışır kalır. Python
sürümü çalışan yedek olarak duruyor.

## Kullanıcı kararları (tartışmaya kapalı)

1. Rust kodu **ayrı depoda**, Python projesi olduğu gibi kalır, yalnızca okunur (istisnalar
   AGENTS.md'de). **PyO3 köprüsü yok.**
2. Arayüz **saf Rust**: `main`'de `eframe`/`egui`; 2026-10-23'ten beri `slint-gecis` dalında
   Slint (software renderer, kendi çizilen başlık çubuğu). Dosya diyalogları `rfd`.
3. **Aşamalı**: her aşama sonunda çalışan program + yerel commit. Push yok.
4. **Tip güvenliği**: string anahtar yok; sabit küme → `enum`, çok değer → `struct`.
5. Kullanıcı komut satırı kullanmıyor: kökteki **`Derle.bat`** çift tıklanır ve **hiçbir yerde
   tuş beklemez** (2026-10-25; hata olursa mesaj 30 sn görünür, pencere kendiliğinden kapanır).
6. Bir parça bilinçli olarak sonraya bırakılabilir; bırakılan şey "Açık kalemler"e yazılır.
7. Program ikonu Python sürümünün ikonu (2026-10-25): `assets/app/pdftouch.ico`, Python'un
   `src/assets/pdftouch.png`'sinden 16–256 px üretildi; exe'ye `build.rs` gömer, Slint başlık
   çubuğu 32 px resmini 16 px çizer.

## Aşama durumu

| Aşama | Commit | Doğrulama |
|---|---|---|
| A0 iskelet, lint'ler, `Derle.bat` | `0d20414` | `Derle.bat` baştan sona |
| A1 `lexer` | `5e5f883` | 3.863 vaka, 1 sapma |
| A2 PyO3 köprüsü | — | **iptal** (kullanıcı, 2026-10-15) |
| A3 `matrix`, `kinds`, `interpreter`, `editor` | `121b61c`, `f12911e` | 4.069 vaka fark yok; 1.100 senaryo bayt birebir |
| A4 `fonts`, `objinfo`, `truetype`, `insert`, `clipboard` | `498f3e2`…`96cb360` | hepsi betikle, fark yok (fontlarda 1 sapma) |
| A5 ölçüm | `cdd9461` | çözümleme 3,2×, düzenleme 9,1× hızlı |
| B0 nesne modeli, font gömme, belge katmanı, PDFium, görüntü (PNG/JPEG) | `176e057`…`9471f88` | `karsilastir_gomme/belge/render.py` |
| B1 kabuk, B2 sayfa görünümü, B2+ tema | `029e42f`, `1fd3a1b`, `198c5d2` | pencere-siz `egui` testleri + gözle |
| B3 paneller, B4 düzenleme, B5 ayarlar, B6 yazdırma, B7 pano | `eaab398`, `39892ab`…`9471f88`, `ccfb1c9`, `ba853a6`, `72181bd` | davranış testleri; Print to PDF'e gerçek iş |
| B8 paketleme, exe ikonu, resim belgesi, sekmeler + kip + arama | 2026-10-21 commit'leri | `target\dist\PDFTouch\` (exe + pdfium.dll + lisanslar) |
| Avare AV-1…AV-8, AV-18 | `ff3fcea`, `95faa1a`, `fecae88`, `86dd7a6` | `pdftouch-print`, `-settings`, `pagerange`, çökmeme borcu |
| **Slint geçişi S0–S6** | `slint-gecis` dalı | süren iş: `docs/SLINT_GECIS.md` |

## Sıradaki adımlar

1. **Slint geçişi** — `docs/SLINT_GECIS.md > Kalan işler` (pencere deneme turu 2026-10-25'te bitti;
   yüksek DPI gözle denemesi kullanıcı kararıyla atlandı; durum çubuğu/bul çubuğu kutularının
   kenarlığı 2026-10-26'da düzeltildi; sırada başlık sekmelerinde klavye gezintisi ve diyalog
   karşılaştırması var).
2. Slint eşitliği tamamlanınca **S7**: egui silinir, `pdftouch-slint` → `pdftouch`, AGENTS.md
   güncellenir, `main`'e birleştirme **kullanıcı onayıyla**. O zamana kadar `Derle.bat`
   kısayolları egui `pdftouch.exe`'yi açar.
3. Avare işler (paralel agent'a verilebilir, `docs/avare.md`): AV-9, AV-10, AV-14, AV-15 (betikler),
   AV-16/AV-17 (görünüm/şerit betikleri), AV-11/AV-13 (bakım).

## Açık kalemler

Bilinçli bırakılanlar ve gözle denenmeyenler. Kapanan kalem buradan silinir.

- **Gözle denenmedi (egui, yalnızca davranış testi var):** Add Text / Edit Object / renk ve sayfa
  pencereleri, sağ tık menüsü; Settings penceresi ve Recent alt menüsü; Import Page(s) önizlemesi;
  parola penceresi; resim nesnesinin gerçek Windows panosuna konması; PDF görüntüleyici kaydının
  gerçek kayıt defterinde; Print > Properties, önizlemede sürükleme, gerçek kâğıt yazıcı; sekme
  şeridi çok belgeyle.
- **Çökmeme:** girdiye bağlı dizi indeksi denetlenmedi (`Derle.bat` yalnızca
  `unwrap/expect/panic/unreachable` yakalar).
- **Tek örnek yok:** Explorer'da çok dosya seçilince her dosya ayrı süreç açar (pencereye
  sürüklenenler aynı pencerede açılır).
- **Arama:** Regex / Match case / Whole words var (`pdftouch_pdfium::FindPattern`, Python
  `core/search.py > compile_pattern` kuralı; 2026-10-25). Python ile karşılaştırma betiği yok
  (Python metni `get_text_range`, Rust karakter karakter okur; satır kutusu birleştirme eşiği farklı).
- **egui'de sürekli kaydırma yok** (kullanıcı kararı 2026-10-21: hazır kütüphane yok); Slint'te var.
- **Python'a taşınan, Python deposunda commit edilmemiş:** sekme şeridi + View/Edit kipi
  (2026-10-21, kullanıcı isteğiyle; `main_window.py`).
- **Küçük sapmalar (Python'dan, bilinçli):** Add Text'te panodan gelen metin sayfanın sol üstüne
  konur (Python: görünür alanın ortası); özellik panelinde döndürme/metin kipi/font satırı
  doğrudan açılır kutu, spin okları yok, nesneye çift tık Edit Object açar; Print'te Status/Type
  satırları yok, dpi formda sunulmaz (aygıt dpi'ı, en çok 300); Settings yalnızca Explorer ve
  görüntüleyici kutularını taşır; pencere konumu saklanmaz (yalnızca boyut).
- **Sınırlar:** yazdırılan sayfa en çok 64 milyon piksel (`MAX_PIXELS`), kopyaları program dizer;
  resim belgesi BMP/GIF(ilk kare)/TIFF(ilk sayfa)/WebP/PNG/JPEG açar, PNG ya da JPEG kaydeder;
  pano bitmap'i yalnızca 24/32 bit; kaplama sınırı `MAX_OVERLAYS = 40`.

## Riskler (hâlâ geçerli)

| Risk | Önlem |
|---|---|
| `lopdf` QPDF kadar dayanıklı değil (hasarlı, nesne akışlı PDF) | aç → kaydet → yeniden aç turu içerik akışlarını birebir korudu (8. sapma) |
| Arayüz kütüphanesi sürüm yükseltmelerinde kırıcı değişiklik | `Cargo.lock` commit edilir, yükseltme ayrı commit |
| `pdfium.dll` dağıtımı | `Derle.bat` DLL'i exe'nin yanına ve dağıtım klasörüne kopyalar, yoksa uyarır |
| `test_ui.py` (1027 satır) Rust'a taşınmaz | mantık çizimden ayrılıp pencere-siz test edilir |

## Dosya düzeni

```
Derle.bat                 fmt + clippy + çökmeme denetimi + test + release + dağıtım + kısayollar
AGENTS.md                 kurallar (tek talimat kaynağı); .claude/CLAUDE.md onu içe aktarır
docs/                     DURUM.md, SLINT_GECIS.md, avare.md
tools/                    Python ile karşılaştırma betikleri (tools/README.md)
vendor/                   pdfium.dll + lisans metinleri (git dışı)
assets/icons/             FatCow ikonları + LICENSE.txt;  assets/app/pdftouch.ico (program ikonu)
crates/pdftouch-core/     lexer, kinds, matrix, fonts, encodings, interpreter, editor, objinfo,
                          truetype, insert, clipboard, pagerange, imagefile (sıfır bağımlılık)
crates/pdftouch-pdf/      lopdf üzerine nesne modeli, gömme, tek sayfa, pano PDF'i, görüntü
crates/pdftouch-doc/      geri alma, sayfa işlemleri, sürüm sayaçları
crates/pdftouch-pdfium/   PDFium render, kaplama, arama
crates/pdftouch-print/    yazdırma yerleşim aritmetiği;  crates/pdftouch-settings/  ayar anahtarları
crates/pdftouch-app/      arayüz. egui bilmeyenler: action, menu, controller, shell (+shell/*), view,
                          gesture, marks, strip, thumbs, tabs, panelstate, dialogform, pagedialog,
                          printdialog, printform, printjob, winprint, store, sysclip, keys, keymap,
                          shellreg, password, colour, icons, appicon, render, slintmenu.
                          egui: app, pageview, panels, dialogs, printdialog_ui, theme (ikili pdftouch).
                          Slint: slintapp + ui/main.slint (ikili pdftouch-slint)
```

## Maliyet (geçişin ölçümü)

Rust satırları boş satır ve belge yorumu dahil; Python ile karşılaştırma kaba bir göstergedir.
Ölçüm 2026-10-21, B6 sonrası:

| Crate (katman) | `src/` | `tests/` | Python karşılığı |
|---|---:|---:|---|
| `pdftouch-core` (L0) | 7.239 | 4.495 | çekirdek ~2.121 |
| `pdftouch-print`, `-settings` (L0) | 560 | 370 | `printing.py` + `settings.py` ~286 |
| `pdftouch-pdf` (L1) | 2.831 | 1.971 | pikepdf'in yerini alan nesne modeli |
| `pdftouch-doc` (L2) | 710 | 825 | `document.py` |
| `pdftouch-pdfium` (L3) | 455 | 378 | `document.py`'nin PDFium yarısı |
| `pdftouch-app` (L4) | 11.893 | 4.059 | `ui/` ~5.944 |
| **Toplam** | **23.688** | **12.098** | Python ~8.075 satır program |

- Dağıtım: egui `pdftouch.exe` ~9,2 MB + `pdfium.dll` ~7,3 MB; Python `dist/PDFTouch` ~152 MB.
- Slint (2026-10-24, S5 sonu): release `pdftouch-slint.exe` ~26,3 MB (egui ~12,7 MB aynı yapıda),
  release derlemesi 4 dk 45 sn.
- **Gözlem:** Rust'ta çekirdek ucuz ve doğrulanabilir; pahalı kalem arayüz (egui'de her şey elle
  kurulur). B4+B7 app'e ~2.700 satır, B3 ~1.050, B6 ~1.500 satır `src/` ekledi.

## Python testlerinin Rust karşılıkları

| Python testi | Rust karşılığı |
|---|---|
| `test_clipboard.py` | `pdftouch-core/tests/clipboard.rs` |
| `test_image.py` | kısmi — `core/tests/imagefile.rs`, `pdf/tests/image.rs`, `app/tests/images.rs` |
| `test_insert.py` | `core/tests/insert.rs`, `tests/truetype.rs` |
| `test_lexer.py` | `core/tests/lexer.rs`, `tests/interpreter.rs` |
| `test_overlay.py` | `pdftouch-pdfium/tests/viewer.rs` |
| `test_pages.py` | `pdftouch-doc/tests/document.rs` + `core/tests/pagerange.rs` |
| `test_printing.py` | `pdftouch-print/tests/printing.rs` + `app/tests/printing.rs` |
| `test_shell_integration.py` | `app/tests/shellreg.rs` (sahte kayıt defteri) |
| `test_surgical.py` | `core/tests/editor.rs`, `interpreter.rs` + `pdfium/tests/viewer.rs` |
| `test_text_edit.py` | `core/tests/editor.rs` |
| `test_ui.py` | **karşılığı olmayacak** — şartname gereği |

## Bilinen sapmalar (bilinçli, test edilmiş)

1. **`i64`'ü aşan tamsayı** Python'da tam korunur, Rust'ta `f64`'e düşer (PDF'te tamsayı 32 bit).
2. **Eğik çizgisi düşmüş sözlük değeri** (`<< /CS RGB >>`): Python `serialize` çöker, Rust `/RGB` yazar.
3. **`PageObject` fonta referans tutmaz**; font kaynak adından yeniden sorulur. Davranış aynı.
4. **32 bitten geniş karakter kodu** (`/ToUnicode`'da `<1000000000>`): Python tutar, Rust fontu
   yüklemez. `karsilastir_fontlar.py` bilinen sapma olarak sayar.
5. **`objinfo`'da sayı yerine sayı olmayan değer** (`/Width`, `/ca`…): Python çöker; Rust ilk
   üçünü 0 sayar, opaklıkları atlar.
6. **`/ColorSpace`/`/Filter`'da ad/tamsayı olmayan değer**: Python `str()`, Rust PDF sözdizimi basar.
7. **`/ToUnicode` üretiminde tek başına vekil karakter**: Python çöker, Rust girdiyi atlar.
8. **Dosya düzeyinde bayt birebirlik yok** (pikepdf ↔ `lopdf`); içerik akışları birebir. Güvenlik
   ağı aç → kaydet → yeniden aç turunda içerik akışları ve nesne sayısı.
9. **`lopdf` gerçel sayıyı `f32` tutar**: nesne modeli sayıları (kutular, `/BBox`) 7 anlamlı haneye
   iner; içerik akışı sayıları buradan geçmez.
10. **Sıkıştırma bombası sınırı** `MAX_STREAM` (512 MiB): Python'da sınır yok.
11. **`/Font` kovasındaki dolaysız font sözlüğü**: Python yeniden kullanır, Rust yeni gömü yazar.
12. **Bayt birebir iki sayfanın yerini değiştirmek**: qpdf dosyayı aynı bırakır (adım yok), `lopdf`
    bırakmaz (adım var). `karsilastir_belge.py` bilinen sapma sayar.
13. **Boşluk kümesi** (`parse_page_range`): Python `strip()` U+001C–U+001F'i kırpar, Rust kırpmaz.
14. **Slint zoom kutusu** sığdırma kipinde yüzde yazar (Python "Fit width"); sürekli kaydırmada
    her sayfanın kendi seçimi yok (yalnızca geçerli sayfa etkileşimli); renk seçici hex + 10 hazır renk.
15. **Arama deseni** (`FindPattern`): Rust `regex` geri başvuru ve look-around bilmez (Python bulur,
    Rust "geçersiz desen" der); "Whole words" ile `(?i)` ortada kalınca Python 3.11+ hata verir, Rust
    arar. `karsilastir_arama.py` bilinen sapma sayar. (Türkçe i/İ/ı/I eşitliği ve `a|ab` sözcük
    sınırı Python gibi yapıldı.)

## A5'ten sonra düzeltilecek (Python'la aynı bırakıldı; ikisinde birlikte düzeltilmeli)

- `Name::to_pdf()` kaçış yapmıyor (`/A#20B` → `/A B`, iki belirteç).
- `cm`/`Tm` eksik işlenenle kısmi matris kuruyor (`1 2 3 cm` → `Matrix(1,2,3,1,0,0)`).
- `fmt_num` çok küçük sayıları sıfıra yuvarlıyor (`1e-9` → `0`, tekil matris).
- TJ dizisinde `true` sayı sayılıyor (zararsız).
- Bozuk `/W` ya da `bfrange` aralığı dört milyar kayıt üretmeye kalkabilir (sınır yok).
- Adı ad olmayan `/BaseFont` (`(Arial)`): Python `rial`, Rust adsız.

Python projesinde kullanıcı isteğiyle tek rapor dosyası var (commit edilmedi):
`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\docs\RUST_GECISINDE_BULUNANLAR.md` — 5 doğrulanmış hata,
3 belirsiz davranış, her biri yeniden üretme komutuyla.

## Nasıl doğrulanır

```
Derle.bat                                     (hepsini yapar, programı açar, tuş beklemez)
python tools\karsilastir_<alan>.py %TEMP%\pdftouch-dogrulama
```
Betik listesi ve beklenen çıktılar `tools/README.md`'de; her biri `FARK YOK` (ya da bilinen sapma
+ `GERCEK FARK YOK`) demeli. `cargo` PATH'te değilse:
`$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
