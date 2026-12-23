# DURUM — nerede kaldık (2026-12-22)

**Yeni oturuma yazılacak tek cümle:** «`docs/DURUM.md`'yi oku ve "Sıradaki adımlar"daki ilk
bitmemiş işten devam et.» `.claude/CLAUDE.md` `AGENTS.md`'yi kendiliğinden yükler.
Okuma sırası: **AGENTS.md** (kurallar, katmanlar, 7 değişmez) → **bu dosya** →
**tools/README.md** (doğrulama).

`docs/` yalnızca `DURUM.md`, `MCP.md` ve `mcp-todo.md`'yi (MCP `feedback` kaydı) tutar. 2026-12-23 temizliğinde silinenler (Python ekran görüntüleri `docs/python-ekran/`, `kompakt-olcu.md`, `mcp-devir.md`, `mcp-eksik-araclar.md`) da `git log`'da. Biten belgeler silindi, eski halleri `git log`'da:
`RUST_GECIS.md` (2026-10-25), `SLINT_YAKINLIK.md` (2026-10-25), `SLINT_GECIS.md` (2026-10-26,
S7'de buraya katıldı). Biten işin anlatısı burada **tek satır**,
ayrıntısı commit mesajında ve testlerde.

## Tek paragrafta

Python/PySide6 PDF nesne düzenleyicisinin (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`, ~8.075 satır)
Rust'a yeniden yazımı. **Bütün aşamalar (A0–A5, B0–B8) bitti**: Qt'siz çekirdek Python'la
karşılaştırma betikleriyle birebir doğrulandı; `lopdf` nesne modeli, belge katmanı, PDFium
render, arayüz (paneller, düzenleme, pano, ayarlar, yazdırma, resim belgesi, sekmeler, View/Edit
kipi, arama, sürekli kaydırma) ve taşınabilir dağıtım klasörü var. Arayüz önce `egui` ile
yazıldı, 2026-10-23…26'da **Slint'e taşındı** (S0–S7); egui S7'de silindi. Dallar: **`main`** =
yalnızca Slint (2026-10-26'da `s7-egui-sil` ileri sarılarak birleştirildi, kullanıcı: "çalışır
durumda teslim et"); eski yedek dallar 2026-12-12 silindi (kullanıcı kararı). Python sürümü çalışan yedek.

## Kullanıcı kararları (tartışmaya kapalı)

1. Rust kodu **ayrı depoda**, Python projesi olduğu gibi kalır, yalnızca okunur (istisnalar
   AGENTS.md'de). **PyO3 köprüsü yok.**
2. Arayüz **saf Rust**: **iced 0.14** (2026-12-17 kararı; Slint 2026-12-18'de, I8'de silindi). Önceki: Slint 1.18 (software renderer, winit, erişilebilirlik; çerçevesiz pencere,
   başlık çubuğu + sekmeler + menü Slint'te çizilirdi). Slint egui'nin yerini almıştı (karar 2026-10-23:
   egui Windows'ta yerel hissettirmiyordu). Dosya diyalogları `rfd`. Slint lisansı seçilmeyecek:
   program yalnızca kullanıcının kendi kullanımı için (kullanıcı kararı 2026-10-26).
3. **Aşamalı**: her aşama sonunda çalışan program + yerel commit. Push yok.
4. **Tip güvenliği**: string anahtar yok; sabit küme → `enum`, çok değer → `struct`.
5. Kullanıcı komut satırı kullanmıyor: kökteki **`Tam-Derle.bat`** (2026-12-23'e kadar `Derle.bat`) çift tıklanır ve **hiçbir yerde
   tuş beklemez** (2026-10-25; hata olursa mesaj 30 sn görünür, pencere kendiliğinden kapanır).
6. Bir parça bilinçli olarak sonraya bırakılabilir; bırakılan şey "Açık kalemler"e yazılır.
7. Program ikonu Python sürümünün ikonu (2026-10-25): `assets/app/pdftouch.ico`, Python'un
   `src/assets/pdftouch.png`'sinden 16–256 px üretildi; exe'ye `pdftouch-iced/build.rs` gömer, pencere
   ikonu 32 px resmidir (`appicon.rs`).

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
| Slint geçişi S0–S6 (kabuk, sekmeler, sürekli kaydırma, paneller, diyaloglar, bul çubuğu) | `slint-gecis` dalı | pencere-siz testler + pencerede gözle deneme turları |
| **S7** egui silindi, tek ikili `pdftouch` (Slint); takılı kalan araç çubuğu ipucu düzeltildi | `s7-egui-sil` dalı | `Derle.bat` temiz, pencere + yüksek DPI denendi |
| Kullanıcı turu: tek arama kutusu (alt bul çubuğu kalktı, `.*`/`Aa`/`ab` düğmeleri), View > Theme yok, Settings açılır liste + ayırıcı, `reg.exe`/`cmd` konsolsuz, View kipinde yapıştırma kapalı, hayalet yalnızca seçili nesneyi gösterir | 2026-10-26 | `Derle.bat` + pencerede |
| Avare AV-9, 10, 11, 13–17: yazdırma, ayar, tek sayfa, piksel, görünüm, şerit betikleri; 3 küçük uyum düzeltmesi (dizi olmayan `/Annots`, küçük resimde yarım piksel, tutamaç arama sırası) | 2026-10-26 | 19 betiğin hepsi `exit=0` (`tools/README.md`) |
| Print önizlemesi Foxit'e yakın: büyük alan, ölçü okları + 210/297 yazıları, gölge + noktalı basılabilir alan, ikonlu `1 of 2` gezinme, `Units: mm`; formda grup kutuları (`Frame`, `frame_groups`) | 2026-10-27 | `Derle.bat` + pencerede |
| Form doldurma (MCP): `list_form_fields`, `fill_form`; AcroForm okuma/yazma `pdftouch-pdf/src/form.rs` | 2026-12-08 | `pdf/tests/form.rs` (6), `mcp/tests/form.rs` (3), clippy temiz; gerçek formla elle denenmedi |
| Düşman girdi: `tests/hostile.rs` (sabit tohumlu bozma, 6 okuyucu); iki gerçek hata: `bfrange` ve `/W` aralığı milyarlarca kayıt üretiyordu, `/W` ve `/Differences` taşıyordu | 2026-11-14 | `Derle.bat`; 200 bin tur de temiz |
| Görünüm uyumu (Python'a): pencere açmadan PNG üretimi (`screens.rs`, `Headless`), ana pencere (özellik başlığı, Filter düğmesi, zoom kutusu), Print penceresi, sayfa diyalogları/Import/About/Unsaved/Shift+Tab | `e382ca5`…`9004461`, `b1ba14d`, `d8d8bbf`, `f90f8a9`, `5a5dffe` | `Derle.bat --qe` temiz; pencerede denendi (2026-11-17): ana pencere, Filter menüsü, Print, Delete Pages, Unsaved, Shift+Tab |
| **Slint → iced geçişi I1–I8** (dal `iced`): `pdftouch-ui` (L3.8) + `pdftouch-iced` (L4); kabuk, sayfa görünümü, diyaloglar, canlı kip, pano, yazdırma, kısayollar, tema, DPI; **I8: Slint silindi, iced = `pdftouch.exe`** | `143b755`…`7a2484f`, I8 `cf38daf` (2026-12-17/18) | `Derle.bat --hizli` temiz; pencere-siz PNG (`headless.rs`); kullanıcı turu yapılmadı |
| Pencere kapanınca süreç biter: `run()` sonrası `process::exit`; kapatma düğmesi/`WM_CLOSE` artık kaydedilmemiş belgeyi sorar (`close_requests`, önceden sormadan kapanıyordu) | 2026-12-20 | clippy; pencerede denenmedi (penceresiz kalan `Portable\pdftouch.exe`'nin kesin kökü bulunamadı) |
| MCP M-7: `--http <port>` kapısı (127.0.0.1, `X-Token` zorunlu, `Host`/`Origin` denetimi, ön uçuş, 16 KB / 12 MB / 10 sn sınırları; `--live` ile pencereye); `getrandom` (kullanıcı kararı) | 2026-12-20 | `mcp/tests/http.rs` (gerçek TCP); tarayıcıdan elle denenmedi |
| MCP M-8: `ocr_image` canlı listede yoktu → eski ikililer (bilerek değil); `Derle.bat` hızlı kiplerde `pdftouch-mcp`'yi de derler, `help` sürüm + araç sayısı | 2026-12-20 | `mcp/tests/protocol.rs` |
| MCP M-5b: `get_pdf` (base64 PDF, sayfa alt kümesi, 4 MB varsayılan sınır, `--redact` ile reddedilir); `Document::extract_pages_bytes` | 2026-12-20 | `mcp/tests/read.rs` |
| MCP M-2: `list_images` (veri çekmeden boyut/filtre/bayt), `extract_image` (100 dpi küçültülmüş; `original`: saklı JPEG ya da yerel boyutta PNG); `PdfFile::xobject_bytes/len` | 2026-12-20 | `mcp/tests/edit.rs` |
| MCP M-3: `get_text` (satırlara gruplanmış metin, `from_line`/`to_line`, `max_chars` + `next`, `with_boxes`, `--redact` ile hash) | 2026-12-20 | `mcp/tests/read.rs` |
| MCP M-6: `estimate: true` (6 araç: cevap yerine `{bytes, items}`), 4 KB üstü veri cevaplarında `bytes` | 2026-12-20 | `mcp/tests/read.rs` |
| MCP M-4: `list_objects`/`list_form_fields`/`find_text` `offset`, `limit`, `total`; form süzgeçleri (`page`, `only_empty`, `only_filled`, `name_prefix`); `list_objects` `fields` | 2026-12-20 | `mcp/tests/read.rs`, `form.rs` |
| MCP M-1: `render_*` için `dpi` (varsayılan 100), `format` png/jpeg, `quality`, `max_px` hepsinde, `render_page` `clip`; resim yanında `bytes`, `dpi` | 2026-12-20 | `mcp/tests/read.rs` |
| MCP M-5a: `add_image` `data` (base64 PNG/JPEG, en çok 8 MB, sihirli bayt denetimi; `path` ile tam biri) | 2026-12-20, bu commit | `mcp/tests/edit.rs`, `ui/tests/live.rs` (canlı kip: ekle, `get_object`, `undo`) |
| `Derle.bat` her kipte `Portable\` klasörünü doldurur ve oradan açar (exe + `pdfium.dll` + lisanslar; klasör silinmez); `pdftouch-mcp.exe` silindi (`main.rs` gitti) (pencere kendi HTTP kapısını taşır; crate kütüphane olarak kalır) | 2026-12-20 | `Derle.bat` çalıştırılmadı (yalnızca betik düzenlendi) |
| Pencerede form doldurma + View kipinde metin seçip kopyalama (0.1.16): doldurulabilir form bir kez anlaşılır (alan listesi sürüm başına önbellekte), durum çubuğunda `Fillable form`, View araç çubuğu açık mavi + `Highlight`/`Reset form`; alanlar açık mavi, boş zorunlu alan kırmızı kenarlı; tıklama onay kutusu/radyoyu doldurur, metin kutusu/listede üstüne `text_input`/`pick_list` açılır (Enter/Tab/başka yere tık yazar, Esc bırakır), Tab alan alan gezer, geri alma View kipinde de açık; metin: sürükle, çift tık kelime, Ctrl+A sayfa, Ctrl+C; BUG 1: çok kutulu onay kutusu seçenek adını (`"ja"`) alır | 2026-12-22 | `pdf/tests/form.rs`, `ui/tests/form.rs`, clippy temiz; pencerede kısmen denendi (vurgu, onay kutusu, radyo; metin kutusu, liste, Tab, geri alma, metin kopyalama denenmedi) |
| Form doldurunca kutu çerçeveleri kayboluyordu (0.1.17): `/NeedAppearances` artık yalnızca gerekince yazılır (çizilemeyen karakter, çok satırlı alan, `/MK` çerçeveli metin/liste); PDFium bayrağı görünce bütün görünümleri baştan üretiyor. Kalan: bayrak yazılan dosyada `/MK`'sız kutular yine çerçevesiz | 2026-12-22 | `pdf/tests/form.rs`, `render_page` ile bakıldı |
| Kullanıcı turu 0.1.19–0.1.24: sayfa dışında bırakılan sürükleme biter; liste seçimi ve temanın koyu mavisi açıldı; yazılar koyulaştı (`web-colors`); `Highlight` düğmesi araç çubuğundan kalktı, `Reset form` View çubuğunun sonunda; MCP düğmesi (`MCP:Off` / gri / yeşil bağlı / kırmızı yazma izni bekliyor); özellik panelinde değiştirilemeyen adlar gri; PDFium 160.0.8179 + `pdfium-render` 0.9.8 | 2026-12-22 | `Derle.bat --qe --hizli`, 894 test; kullanıcı denedi: sayfa dışında bırakma, yazı görünümü ve renkler çalışıyor |
| `Portable\`ye `pdfium.dll` kopyalanmıyordu (`Derle.bat`, `for` değişkeni) | 2026-12-22 | `Derle.bat --hizli` sonrası DLL klasörde |
| Penceresiz arayüz testleri iced için yeniden yazıldı (0.1.25, `e64bc8d`): `src/testwindow.rs` programın `update`/`view`'ını ve iced görevlerini (odak, ekran resmi) pencere açmadan yürütür; `live_mode` (canlı kip), `pictures` (ekran resimleri, `$PDFTOUCH_SHOTS`) | 2026-12-22 | `Derle.bat --qe --hizli` |
| MCP `type_text` odaktaki Bul kutusuna (0.1.26), sayfa numarası ve özellik kutularına (0.1.27) da yazar; satır sonu o kutunun Enter'ıdır | 2026-12-22 | `testwindow/live_mode.rs` |
| Fare hareketinde sayfa baştan okunmuyor (0.1.28): `Document::object_kinds` nesne türlerini dosya değişene kadar tutar; hover 3000 nesnede 42,5 ms → 0,01 ms | 2026-12-22 | `doc/tests/document.rs`, `ui/tests/shell.rs` |
| Üst üste binme (0.1.29): kırpmadan çıkan nesne sırasını korur, boyutlandırma ve özellik paneli de kırpmadan kurtarır, çoklu sürüklemede önizleme bir kez çizilir | 2026-12-22 | `core/tests/clipboard.rs`, `pdfium/tests/viewer.rs`, `ui/tests/panels.rs`, `ui/tests/marks.rs` |
| Büyüyen kopyalar (0.1.30): yapıştırma aynı içerikli görüntü/fontu yeniden kullanır, geri alınca dosyadan çıkar (586 KB dosya, 10 yapıştırma: 6442 → 586 KB); kopyalanan kaynak son pano bırakınca bellekten silinir; içerik akışını paylaşan iki sayfada birinin düzenlemesi ötekini silmiyor | 2026-12-22 | `doc/tests/document.rs` |
| Çalışmayanlar (0.1.31): form doldurmayı geri alınca alanın sayfasında kalır; pencereye bırakılan resim Edit kipinde sayfaya konur (View kipinde belge olarak açılır); pencere boyutu ve büyütülmüş hali hatırlanır; küçük resimler ekran yoğunluğunda çizilir | 2026-12-22 | `ui/tests/form.rs`, `testwindow/window.rs`, `Derle.bat --qe --hizli` |
| Taşıdıkça yavaşlama (0.1.32): aynı nesneyi yeniden taşımak içeriği büyütmüyor (3000 nesne, 20 taşıma sonrası bir taşıma: 896 → 29 ms); toplu düzenleme içeriği tek geçişte yazar; uzun `BT…ET` yorumlaması artık karesel değil | 2026-12-22 | `core/tests/editor.rs`, `pdfium/tests/viewer.rs` |
| Açık kalemler (0.1.33): Add Text / Add Image / OCR geri alınınca font ve görüntü dosyadan çıkar; içerik akışını paylaşan sayfaların hepsinin sürümü artar; yarım yazılmış özellik değeri ve açık seçenek listesi sekme kapanınca öteki belgeye geçmez; MCP `move_object` da nesneyi kırpmadan kurtarır (`transform_out_of_clips` çekirdekte, pencereyle ortak) | 2026-12-22 | `doc/tests/document.rs`, `ui/tests/panelstate.rs`, `mcp/tests/edit.rs`; clippy + bütün testler |
| MCP okuma (0.1.34): `get_text` çok sütunlu sayfayı sütun sütun okur (`session/columns.rs`; kanıt yoksa eskisi gibi), satır içi resimde `encoded_bytes`, kırpılmış resimde `extract_image` yalnızca görünen kısmı verir; testler `vendor/pdfium.dll`'i yeni cargo klasör düzeninde bulamayıp sessizce atlanıyordu, düzeltildi | 2026-12-22 | `mcp/tests/read.rs`, `Derle.bat --qe --hizli` |
| Klavyeyle form (0.1.35, kullanıcı isteği): Tab / Shift+Tab onay kutusu ve radyonun her kutusunda da durur, Space işaretler (tıklama da klavyeyi o kutuya verir); çok satırlı alan satırlı kutuyla açılır (Enter yeni satır, Ctrl+Enter / Tab / başka yere tık yazar, Esc bırakır); değişmeyen değer geri alma adımı üretmez | 2026-12-22 | `ui/tests/form.rs`, `testwindow/form.rs` (gerçek tuş olayları), `Derle.bat --qe --hizli` |
| Gerçek pencerede deneme ve çıkan hatalar (0.1.36): parolalı dosya ilk değişikliğe kadar boş görünüyordu (PDFium'a parola verilmiyordu; Import önizlemesi de); yanlış paroladan sonra kutu klavyeyi kaybediyordu; uzun durum mesajı sağdaki kutuları eziyordu; açılışta zoom kutusu `Fit Page` yerine yüzde gösteriyordu | 2026-12-22 | `ui/tests/password.rs`, `testwindow/window.rs`, gerçek pencere, `Derle.bat --qe --hizli` |
| Açılır listenin ok düğmesi kâğıda ve yazdırma önizlemesine çıkmaz (yazdırmaya özel bellek kopyasında liste düz yazı alanı olur, `PdfFile::paper_bytes`; form çizimini kapatmak bütün alanları siliyordu); `Fit Page` / `Fit Width` sayfa alanı değişince (Edit kipi, panel, pencere boyutu) yeniden uygulanır, sığdırma belge başına hatırlanır (0.1.37) | 2026-12-22 | `ui/tests/form.rs`, `testwindow/window.rs`, `Derle.bat --qe --hizli`; gerçek pencerede denenmedi |
| Tek derleme, tek çıktı (0.1.38, kullanıcı isteği): `Derle.bat` yerine `Tam-Derle.bat` (yalnızca `Portable\`, soru yok) ve `Debug.bat` (ajan); LTO'suz kip kalktı; exe Visual C++ kitaplığı istemez (`crt-static`); `vendor/pdfium.dll` eksik ya da eskiyse derleme durur (eski DLL ile sayfalar bembeyaz, yalnızca form kutuları görünüyordu); kısayollar git'ten çıktı | 2026-12-23 | `Tam-Derle.bat --qe` temiz; `Portable\` başka klasöre kopyalanıp açıldı |

## Sıradaki adımlar

**Büyük plan (ileride, kullanıcı kararı 2026-12-20):** (çok istemcili pencere bitti: boru silindi, pencere kendi HTTP kapısını taşıyor, 0.1.13)
- `get_text` çok sütun ve `extract_image` kutusu bitti (0.1.34).
- **Kullanıcının seçimini bekleyen iki iş (2026-12-22):** (1) OCR+ (8. madde, b); (2) tek pencere (`Açık kalemler > Tek örnek yok`). İkisi de önce kısa plan ister.
- Kendi başlık çubuğumuz (ad, sekmeler, pencere düğmeleri) ve Open üstüne gelince son dosyalar listesi (0.1.39). Gerçek pencerede fareyle denenecek: sürükleme, çift tıkla büyütme, kenardan boyutlandırma, büyütülmüş pencerede görev çubuğu, listenin açılıp kapanması.
- 0.1.40: Open yanındaki ok kalktı; `Print Preview…` (Ctrl+P) + pencere açmadan yazdıran `Print` (Python'da yok; bütün sayfalar, 1 kopya, son ayarlar); Print penceresi daraltıldı; önizleme büyütme (liste + tekerlek, sol tuşla kaydırma). Gerçek pencerede ve yazıcıda denenmedi.
- 0.1.41: Print penceresi hizalandı (etiket sütunu, sağ sütun), %10 geniş, önizleme büyüdü; önizlemede tıklama Fit Page ↔ seçili yüzde (varsayılan 500), basılı sürükleme kaydırır. Fareyle denenmedi.
- 0.1.37 gerçek pencerede denenecek: View/Edit düğmesinde sayfa sığmalı; listeli formun Print önizlemesinde ok görünmemeli.

**iced geçişi (2026-12-18):** I1–I8 bitti; I8 `cf38daf` Slint'i sildi (`pdftouch.exe` artık iced). Sıradaki: kullanıcı turu (iced penceresi elle).

**Görünüm uyumu işi (kullanıcı isteği, 2026-11-14):** Rust arayüzü Python'a görsel olarak çok
benzemeli; piksel piksel değil, **fark en çok %5**. Öncelik **Print penceresi** (önizleme dahil).
Referans (2026-12-23'te silindi, `git show c60a383:docs/python-ekran/...`): Python sürümünün 60 görüntüsü (`view/` açılış kipi, `edit/` düzenleme
kipi + bütün menüler, bağlam menüleri ve diyaloglar). Test PDF'i kodla üretildi, kişisel veri yok.
Görüntüler Qt `QWidget.grab()` ile pencere açılmadan alındı (fare/klavye kullanılmaz). Dosya, renk ve
sayfa ayarı diyalogları Windows'un kendisidir: Qt sürümü çizildi / sayfa ayarı yok.

1. **Bitti (2026-11-17):** Rust görüntüleri pencere açmadan üretiliyor (`tests/screens.rs`, `slintapp::Headless`; çıktı `$PDFTOUCH_SHOTS` ya da `target/tmp/rust-ekran`). Başsız çizimde menü Slint'in kendi açılır menüsüdür (gerçek Windows menüsü başka görünür), bu yüzden menüde içerik (sıra, ikon, kısayol) karşılaştırılır, piksel değil.
2. **Bitti (2026-11-17):** ana pencere (`Property | Value` başlığı, Filter düğmesi, zoom kutusu `Fit Width`/`Fit Page`; yeni belge Python gibi sayfaya oturur (Fit Page, kullanıcı kararı 2026-12-09)) ve Print penceresi Python'a yaklaştırıldı. Rust'ta fazladan: arama düğmeleri ve `(Enter: next)` ipucu (kullanıcı isteğiyle).
3. **Print penceresi:** 2026-11-17 sıkı kontroller (`Compact`: 12 px yazı, 23 px kutu, 25 px düğme = Qt Fusion ölçüsü; Python görüntüleri %125'te alınmış, genişlikler ÷1,25) ile Python'a oturdu; Print What kesilmesi ve kaydırma gitti. Kalan: (b) ana pencere koyu perde altında; sayı kutularına yukarı/aşağı okları eklendi (2026-12-08, `Field.spin`/`Spin::stepped`, sayfa aralığı, kopya, yüzde, konum); açılır listeler kendi `PopupWindow`'umuz, gerçek pencerede elle denenmeli.
4. **Menü davranışı:** menü açıkken başka başlığın üstüne gelince o menü açılsın (Windows gibi); Open
   okunun Recent Files listesi fareyle üstünde durunca hemen açılsın. İlk deneme (`10b56db`, geri
   alındı `b3d0bf5`) menü Esc ile kapanınca durumu bilemiyordu; Slint `ContextMenuArea`'nın kapanma
   bildirimi yok. Başka yol: menüyü kendi `PopupWindow`'umuzla çizmek. Kullanıcı onayıyla.
5. **Diğer diyaloglar ve menüler:** büyük farklar kapandı (2026-11-17, `5a5dffe`). **Kalan (bilinçli ya da küçük):** Shortcuts **bitti (2026-12-12)**: Python'un aynısı (17 satır, `Kind::Pair` kalın tuş | açıklama, mavi bilgi simgesi; tek fark düğme `Close`, Python `OK`); View > Toolbars alt menüsü yok; Window menüsünde ek Next/Previous Document var; New… diyaloğu **bitti (2026-12-12)**: PDF sayfası (standart/özel mm) ya da resim (pano/boş beyaz, dpi); tek fark düzen (liste yerine açılır liste, mm kutuları tam sayı gösterir); Import önizlemesi Python ölçüsünde (2026-12-10: sol sütun ~300 px, sayfa ~385×500); Add Text / Password / PrintProgress / renk diyalogları başsız görüntüde alınmadı (kod karşılaştırıldı).
6. **Bitti (2026-11-17):** `Derle.bat --qe` temiz; pencerede denendi: açılış (View kipi, `Fit Width`), Edit kipi (`Property | Value`), Filter düğmesi menüyü açıyor (açılır pencere `PrintWindow`'da siyah çıkar, içeriği görülemedi), Print (Status/Type, Pages from, gri oklar, önizleme), Delete Pages, Unsaved (`Save`/`Discard`/`Cancel`), Shift+Tab Previous Object (ilk nesneden sona sarar). Denenmedi: Import, Add Text, Password, About, Shortcuts.

**2026-12-10 oturumu:** `a53f92a` Fit Page açılış, `1eed03c` Print ilerleme Python gibi (`Printing…` + yüzde), `a2df4e2`/`c9ea247`/`46ff7ef` Derle.bat 3 seçenek (1 günlük debug, 2 LTO'suz, 3 tam). **Sıradaki:** 5. maddede kalan küçük görsel farklar — görsel işler Opus'ta (kullanıcı isteği); 4. ve 8. madde kullanıcı kararı bekliyor; Print ilerleme penceresi gerçek yazdırmada gözle denenmedi.

Eskiden kalan, bekleyen:
- "Gözle denenmedi" listesindeki parçalar kullanıcı kullandıkça kapanır.
6. **MCP sunucusu — bitti (2026-11-18, M1 `45391a7` … M6b `c357207`, M7 bu commit):** kurallar, araçlar, bağlanma ve elle denenecekler `docs/MCP.md`'de; ayrıntı commit'lerde. Açık: `docs/MCP.md > Elle denenecekler`.

7. **Form doldurma (F1, kullanıcı isteği 2026-12-08) — kod bitti, pencerede kısmen denendi:** MCP'ye `list_form_fields` + `fill_form` (AcroForm: metin, onay kutusu, radyo, açılır liste/liste kutusu; değer `/V` + basit `/AP`; `/NeedAppearances` yalnızca gerekince). Katmanlar: `pdftouch-pdf/src/form.rs` (L1), `Document::form_fields/fill_form` (L2, tek geri alma adımı), `pdftouch-mcp` (araçlar + batch adımı). Testler: `pdf/tests/form.rs`, `mcp/tests/form.rs`. **Kalan:** (a) gerçek bir form PDF'inde pencerede + başka okuyucuda denemek (`docs/MCP.md > Elle denenecekler`); (b) ~~bitti~~: `/AP` Helvetica + `/Differences` ile ğ Ğ ş Ş ı İ'yi çizer (genişlikler dahil); WinAnsi 128–159 (€ … ™ vb.) kendi koduyla, WinAnsi dışı karakterler `?` olur ve `NeedAppearances` yazılır; liste kutusu `/Q` hizalar ve seçili öğeye kaydırır (`/TI` yazılır); (c) ~~bitti~~: `/Q` Helvetica genişlikleriyle, `/DA` rengi (g/rg/k) + boyutu (0 = sığdır), çok seçimli liste kutusu (`fill_form` dizi alır, `/V` dizi + `/I`, `multi_select` alanı); (d) ~~bitti 2026-12-22~~: pencerede form doldurma (Açık kalemler > Form doldurma); (e) Python karşılığı yok, karşılaştırma betiği yok.

8. **OCR (kullanıcı onayı 2026-12-12):** (a) **BİTTİ** — yeni crate `pdftouch-ocr` (L3, `windows` crate'i yalnızca burada), Object > OCR ve OCR (invisible text) (`Action::Ocr`/`OcrInvisible`, tek görüntü seçiliyken açık), MCP `ocr_image`; satırlar görüntünün matrisine göre Add Text'in insert yoluyla (`add_text_as`, `Tr 3` seçeneği) tek geri alma adımında yazılır; Windows OCR dili yoksa hata mesajı, testler atlanır. Bilinen sınır: yazı tipi genişliği satır genişliğine uydurulmaz (Tz yok), renk hep siyah. (b) **OCR+** bekliyor: seçili alanın görüntüsü MCP ile bağlı yapay zekâya verilir, o biçime (kalın, hizalama, tablo) dikkat ederek mevcut ekleme araçlarıyla tek geri alma adımında yazar; MCP'ye "seçili alanın görüntüsü" aracı gerekir (`render_object` buna yakın); yalnızca bağlı bir yapay zekâ varken çalışır.

## Açık kalemler

Bilinçli bırakılanlar ve gözle denenmeyenler. Kapanan kalem buradan silinir.

- **Form doldurma, pencerede (2026-12-22) — bilinçli bırakılanlar:** çok seçimli liste kutusu pencerede tek seçim alır (MCP
  dizi alır); açılır listede seçim fareyle yapılır (Tab durur, ok tuşları
  seçmez); Reset Form onay sormaz (Undo geri alır); hesaplanan alanlar,
  JavaScript, imza alanı, Flatten, FDF/XFDF yok. Vurgu ayarı kalıcı değil (her açılışta açık).
- ~~**MCP BUG 2** (`ui_state` sonrası HTTP kapısı cevapsız)~~ bitti 2026-12-22 (0.1.18): iced'in `is_focused`'u
  ekranda olmayan kutu için hiç cevap üretmiyordu; `iced/src/live.rs` `FindFocus` her zaman cevaplar. Canlı pencerede denendi.

- **Gözle denendi (Slint, 2026-10-25/26):** sürükle-bırak, önizlemede sürükleme, Print to PDF'e
  gerçek yazdırma, snap/Win+ok, bul çubuğu, koyu tema, özellik grupları, Ctrl+Tab, dikey sekme,
  yatay sekmede ok tuşları, About/Shortcuts/Settings, Edit kipi + seçme + sürükleyerek taşıma;
  **yüksek DPI** (S7'de: ekran %135 ve `SLINT_SCALE_FACTOR=2`; küçük resimler ekran yoğunluğunda keskin).
- **Gözle denendi (iced, 2026-12-22):** form doldurma (klavye ve fare), Highlight / Reset form, Add Text,
  Edit Text, geri al / yinele, Import Page(s), parola penceresi, metin seçip kopyalama, Save As, Print to PDF.
- **Gözle denenmedi (yalnızca davranış testi var):** renk ve sayfa pencereleri; resim nesnesinin gerçek Windows
  panosuna konması; PDF görüntüleyici kaydının gerçek kayıt defterinde; Print > Properties, gerçek
  kâğıt yazıcı; dikey sekme şeridinde ok tuşları.
- **Ölçek değişince pencere boyutu:** `SLINT_SCALE_FACTOR=2` ile (OS %135) kayıtlı boyut ekrandan
  taştı; büyütünce düzeldi. Gerçek OS ölçek değişiminde görülmedi (denenmedi).
- **Çökmeme:** `clippy::indexing_slicing` ile elle yazılı kodda ~85 nokta sayıldı (2026-11-14);
  `pdftouch-pdf`, `-doc` ve `-app`'taki 27'si aynı gün `get()`/desenle çevrildi (kalan: 0).
  `pdftouch-core`'daki 27'si de `get()`/desenle çevrildi (2026-12-09; kalan: 0). `Derle.bat` yalnızca
  `unwrap/expect/panic/unreachable` yakalar; indeks için `cargo clippy -W clippy::indexing_slicing` elle koşulur.
  Bozuk PDF vakaları `pdftouch-doc/tests/hostile.rs`'te (2026-12-09); buradan 3 gerçek hata çıktı ve düzeltildi: lexer'da sınırsız dizi/sözlük özyinelemesi (yığın taşması), `rotate_pages` taşması, `convert` içinde döngülü/dallanan referanslarda üstel bellek.
- **MCP HTTP kapısı gerçek tarayıcı eklentisinden denenmedi** (yalnızca `mcp/tests/http.rs`); eklentinin gerçek `Origin`
  değeri görülüp `MCP.md`'ye yazılmalı.
- **Tek örnek yok:** Explorer'da çok dosya seçilince her dosya ayrı süreç açar (pencereye
  sürüklenenler aynı pencerede açılır).
- **Arama:** Regex / Match case / Whole words var (`pdftouch_pdfium::FindPattern`, Python
  `core/search.py > compile_pattern` kuralı; 2026-10-25). Python ile karşılaştırma betiği yok
  (Python metni `get_text_range`, Rust karakter karakter okur; satır kutusu birleştirme eşiği farklı).
- **Python'a taşınan, Python deposunda commit edilmemiş:** sekme şeridi + View/Edit kipi
  (2026-10-21, kullanıcı isteğiyle; `main_window.py`).
- **Küçük sapmalar (Python'dan, bilinçli):** Close ek olarak Ctrl+W, Find Next/Previous ek olarak Ctrl+K / Ctrl+Shift+K (Python'da yok, Python kısayolları öncelikli; 2026-11-17); Add Text'te panodan gelen metin sayfanın sol üstüne
  konur (Python: görünür alanın ortası); özellik panelinde döndürme/metin kipi/font satırı
  doğrudan açılır kutu, spin okları yok, nesneye çift tık Edit Object açar; Print'te Status/Type
  satırları yok, dpi formda sunulmaz (aygıt dpi'ı, en çok 300); Settings Explorer, görüntüleyici,
  sekme yeri ve tema (açılır liste; 2026-10-26 kullanıcı isteğiyle View > Theme kaldırıldı) taşır; pencere konumu saklanmaz (yalnızca boyut).
- **Sınırlar:** yazdırılan sayfa en çok 64 milyon piksel (`MAX_PIXELS`), kopyaları program dizer;
  resim belgesi BMP/GIF(ilk kare)/TIFF(ilk sayfa)/WebP/PNG/JPEG açar, PNG ya da JPEG kaydeder;
  pano bitmap'i yalnızca 24/32 bit; kaplama sınırı `MAX_OVERLAYS = 40`.

- **Python karşılaştırması (0.1.29–0.1.33 sonrası) koşulmadı:** Python sürümü ve `pikepdf` bu bilgisayarda yok
  (2026-12-22). Betikler Rust klasörünü artık kendi yerlerinden bulur; Python klasörü (`PY_SRC`) hâlâ sabit yol.
- **`get_text` sütun sınırları:** iki yanı da uzun yazılı tablo sütun sanılır; 5 satırdan kısa sütun ve 0,8 em'den
  dar oluk bölünmez; döndürülmüş metin aramaya girmez. `extract_image` `original` saklı JPEG'i kırpmadan verir.

## Riskler (hâlâ geçerli)

| Risk | Önlem |
|---|---|
| `lopdf` QPDF kadar dayanıklı değil (hasarlı, nesne akışlı PDF) | aç → kaydet → yeniden aç turu içerik akışlarını birebir korudu (8. sapma) |
| Arayüz kütüphanesi sürüm yükseltmelerinde kırıcı değişiklik | `Cargo.lock` commit edilir, yükseltme ayrı commit |
| `pdfium.dll` dağıtımı | `Tam-Derle.bat` DLL'i `Portable\`a kopyalar; eksik ya da eskiyse derlemeden durur |
| `test_ui.py` (1027 satır) Rust'a taşınmaz | mantık çizimden ayrılıp pencere-siz test edilir |

## Dosya düzeni

```
Tam-Derle.bat             fmt + clippy + çökmeme denetimi + test + release + Portable\ + kısayollar
Debug.bat                 aynı denetim + test + debug exe (ajan)
AGENTS.md                 kurallar (tek talimat kaynağı); .claude/CLAUDE.md onu içe aktarır
docs/                     DURUM.md, MCP.md, iş tanımları
tools/                    Python ile karşılaştırma betikleri (tools/README.md)
vendor/                   pdfium.dll + lisans metinleri (git dışı)
assets/icons/             FatCow ikonları + LICENSE.txt;  assets/app/pdftouch.ico (program ikonu)
crates/pdftouch-core/     lexer, kinds, matrix, fonts, encodings, interpreter, editor, objinfo,
                          truetype, insert, clipboard, pagerange, imagefile (sıfır bağımlılık)
crates/pdftouch-pdf/      lopdf üzerine nesne modeli, gömme, tek sayfa, pano PDF'i, görüntü
crates/pdftouch-doc/      geri alma, sayfa işlemleri, sürüm sayaçları
crates/pdftouch-pdfium/   PDFium render, kaplama, arama
crates/pdftouch-print/    yazdırma yerleşim aritmetiği;  crates/pdftouch-settings/  ayar anahtarları
crates/pdftouch-mcp/      MCP sunucusu (stdio, --http);  crates/pdftouch-ocr/  Windows OCR
crates/pdftouch-ui/       pencere kütüphanesi bilmeyen arayüz mantığı: action, menu, controller, shell,
                          view, gesture, marks, strip, panelstate, dialogform, printform, store, live, httpgate ...
crates/pdftouch-iced/     arayüz (iced), ikili `pdftouch`; build.rs exe ikonu; headless.rs başsız PNG;
                          tests/layers.rs katman testi (Slint ön yüzü `pdftouch-app` I8'de silindi)
```

## Arayüz (Slint, tarihçe) — kod nerede, nasıl değişir

> **2026-12-18 (I8):** Slint ön yüzü silindi; bu bölüm `main` dalındaki Slint sürümünü anlatır. Bugünkü
> arayüz `crates/pdftouch-iced/` (iced), mantık `pdftouch-ui`'de; görünüm denetimi `headless.rs` PNG'leriyle.

- `slintapp.rs` + `ui/main.slint` Slint'i bilen tek yer: modelleri doldurur (`sync`), geri
  çağrıları `Controller`'a bağlar, `Effect`leri uygular. Mantık pencere-siz: `controller`,
  `gesture` (sayfa fare durum makinesi), `marks` (kaplama → `Mark`), `strip` (sürekli kaydırma),
  `panelstate`, `dialogform` (diyaloglar veri olarak, tek `FormDialog` çizer), `printform`, `keymap`.
- **Üretilmiş bloklar** `main.slint`'te elle düzenlenmez: menü çubuğu (`slintmenu::skeleton()`) ve
  bağlam menüsü (`context_skeleton()`). Menü değişince:
  `UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1`.
- Kısayollar MenuItem'da değil `keymap.rs` + pencere `FocusScope`'unda; metin kutusu odaktayken
  kopyala/seç tuşları kutuda kalır. Menü satırında `&` yazmak için `&&`. Sekme şeridi odaktayken
  pencerenin `capture-key-pressed`'i ok tuşlarını şeride bırakır.
- Renkler `Colors` global'inde, Python adlarıyla (`theme::Palette`'ten; pencere `#f0f0f0`, sayfa alanı
  `#a0a0a0`, vurgu `#3399ff`). Yazı tipi Segoe UI 12 px, ipucu gecikmesi 150 ms.
- Segoe UI'da olmayan karakterler (▸ ▾ gibi) software renderer'da **hiç çizilmez**: ok gerekiyorsa
  `Path` kullan. Gizli öğe yer kaplamasın diye `visible: false` yetmez, `width: 0` da gerekir.

## Pencere deneme aracı (ajan için)

- Scratchpad'e PowerShell betiği: `SetProcessDPIAware` **şart** (yoksa 150%'de görüntü kırpık),
  `GetWindowRect` + `PrintWindow(h, dc, 2)` ile **yalnızca uygulama penceresi** (tam ekran yok),
  `SetCursorPos` + `mouse_event` ile tık, `SendKeys` ile tuş.
- Program `$env:LOCALAPPDATA = "<scratchpad>\lad"` ile başlatılır: ayarlar ve Recent Files
  kullanıcınınkinden ayrı kalır (kişisel veri ekrana gelmez, ilk açılış da denenebilir).
- Yüksek DPI: sistem ölçeğine dokunmadan `$env:SLINT_SCALE_FACTOR = "1.5"` ile başlat (Slint dönemi; iced için karşılığı denenmedi — TODO).
- Sürükle-bırak: betikte bir WinForms penceresi `MouseDown`'da `DoDragDrop(FileDropList)` çağırır,
  ayrı bir runspace `SetCursorPos` + `mouse_event` ile basıp uygulamaya taşır ve bırakır.
- Snap: `keybd_event` yerine `SendInput` (Win + ok, genişletilmiş bayrak); Snap Assist sonraki tuşu
  yutar: her adımdan sonra Esc + `SetForegroundWindow`. Makinede iki ekran var (ikincisi solda).
- Gerçek yazdırma: varsayılan yazıcı "Microsoft Print to PDF"; "Save Print Output As" penceresinin
  ekran görüntüsü alınmaz, Alt+N ile scratchpad yolu yazılıp Enter.
- Deneme PDF'i kodla üretilir; kişisel veri kullanılmaz. Python'la yan yana bakmak için
  `pythonw -m pdfedit a.pdf` (çalışma dizini `Phyton\PDFTouch\src`, `PYTHONDONTWRITEBYTECODE=1`).
- Denemeden sonra açılan pencereler kapatılır. Ekrandan kopyalama (`CopyFromScreen`) **yok**:
  pencere kapanmışsa başka uygulamaları yakalar.

## Maliyet (geçişin ölçümü)

Rust satırları boş satır ve belge yorumu dahil (`wc -l`); Python ile karşılaştırma kaba bir
göstergedir. Ölçüm 2026-10-26, S7 sonrası (yalnızca Slint):

| Crate (katman) | `src/` | `tests/` | Python karşılığı |
|---|---:|---:|---|
| `pdftouch-core` (L0) | 7.237 | 4.495 | çekirdek ~2.121 |
| `pdftouch-print`, `-settings` (L0) | 566 | 370 | `printing.py` + `settings.py` ~286 |
| `pdftouch-pdf` (L1) | 2.973 | 2.133 | pikepdf'in yerini alan nesne modeli |
| `pdftouch-doc` (L2) | 722 | 825 | `document.py` |
| `pdftouch-pdfium` (L3) | 762 | 562 | `document.py`'nin PDFium yarısı |
| `pdftouch-app` (L4) | 16.222 + 3.130 `.slint` | 6.027 | `ui/` ~5.944 |
| **Toplam** | **28.482 + 3.130** | **14.412** | Python ~8.075 satır program |

- **Form düzeltmeleri + BUG 2 (2026-12-22, 0.1.17–0.1.18):** iki commit, debug derleme; release süresi ve boyutu ölçülmedi. Tek oturum, ajan yok.
- **Kullanıcı turu 0.1.19–0.1.24 (2026-12-22):** her adım bir commit, debug derleme; release süresi ve boyutu ölçülmedi. Tek oturum, ajan yok.
- **MCP (M1–M7, 2026-11-18):** `pdftouch-mcp` `src/` 8053, `tests/` 3174 satır; app tarafı (`live.rs`, `pipe.rs`, `shell/lend.rs`, `tests/live*.rs`) 1059 satır + `slintapp.rs`'e ~420 (`wc -l`); `pdftouch-mcp.exe` 7,1 MB; 7 ajan oturumu (4 Opus-low, 3 Sonnet-medium), sırayla; 2026-11-18'de 793 test.
- **egui → Slint geçişinin bedeli:** S7'de egui yarısı silinince app `src/` 19.688 → 16.222 (−3.466),
  `tests/` 6.502 → 6.027 (−475). Karşılaştırma: 2026-10-21'de app (yalnızca egui) `src/` 11.893
  satırdı; bugün Slint ile 16.222 + 3.130 `.slint` (sürekli kaydırma, bul çubuğu, kendi başlık
  çubuğu, veri olarak diyaloglar dahil).
- Dağıtım (2026-10-26): `pdftouch.exe` (Slint) ~26,6 MB, dağıtım klasörü 32,4 MB (exe + `pdfium.dll`
  + lisanslar); egui exe'si ~9,2–12,7 MB'tı. Python `dist/PDFTouch` ~152 MB.
- Release derlemesi: `Derle.bat` içinde 4 dk 50 sn; yalnızca `pdftouch-app` değişince de ~4 dk 46 sn
  (pahalı kısım `main.slint`'ten üretilen kod).
- **Derleme süreleri (2026-12-10, `--timings`):** sıfırdan release 939 sn duvar / 4.225 CPU-sn; en ağır birim `pdftouch-app` 455 CPU-sn (üretilen `main.slint` kodu + LTO, tek parça, paralel değil); Slint + font/metin kütüphaneleri ~%28. Tam `Derle.bat` 488 sn (release 300, clippy 66 + 49, testler ~46). Arayüz değişikliğinden sonra release: LTO'lu 5 dk, LTO'suz (`--ltosuz`) 3 dk 44 sn; `--hizli` toplam ~4 dk. Kalıcı hızlanma için düşünülen: üretilen Slint kodunu ayrı crate'e almak (yeni crate, kullanıcı kararı).
- **OCR (2026-12-12):** yeni crate `pdftouch-ocr` ~330 satır `src/` + ~170 `tests/`; tek yeni dış bağımlılık `windows` 0.62 (features: Foundation, Globalization, Graphics_Imaging, Media_Ocr, Storage_Streams, Win32_System_WinRT; `Cargo.lock`ta zaten vardı); debug exe 55,01 → 55,26 MB (+0,25 MB; release boyutu bu oturumda ölçülmedi, `--hizli`); tam `Derle.bat` 2026-12-12 `--hizli`: 850 test temiz; bir ajan oturumu (Sonnet)
- **MCP M-5a (2026-12-20):** `src/` +~90, `tests/` +~130 satır (elle base64 çözücü, yeni bağımlılık yok); bir ajan oturumu (Opus).
- **MCP M-1 (2026-12-20, `711ada3`):** `src/` +406 / −52, `tests/` +73 satır (JPEG `pdftouch_pdf::encode_jpeg` ile; yeni bağımlılık yok); bir ajan oturumu (Opus).
- **MCP M-4 (2026-12-20, `cc8b99d`):** `src/` +172 / −17, `tests/` +64 satır; bir ajan oturumu (Opus).
- **MCP M-6 (2026-12-20):** `src/` ~+120, `tests/` +55 satır; yeni bağımlılık yok; ana oturum (Opus, ajansız).
- **MCP M-3 (2026-12-20):** `src/` ~+260 (yeni `session/text.rs` ~200), `tests/` +85 satır; yeni bağımlılık yok; ana oturum (Opus, ajansız).
- **MCP M-2 (2026-12-20):** `pdftouch-mcp/src/` ~+330 (yeni `session/images.rs` ~190), `pdftouch-pdf/src/` +27, `tests/` +75 satır; yeni bağımlılık yok; ana oturum (Opus, ajansız).
- **MCP M-5b (2026-12-20):** `pdftouch-mcp/src/` ~+110, `pdftouch-doc/src/` +8, `tests/` +32 satır; yeni bağımlılık yok; ana oturum (Opus, ajansız).
- **MCP M-8 (2026-12-20):** `src/` +7, `tests/` +32 satır, `Derle.bat` 2 satır; ana oturum (Opus, ajansız).
- **MCP M-7 (2026-12-20):** `src/` ~+430 (yeni `http.rs` ~380, `live.rs` +80, `main.rs` +60), `tests/` +165 satır; yeni bağımlılık `getrandom` 0.3 (`Cargo.lock`'ta zaten vardı); ana oturum (Opus, ajansız).
- **MCP boru çakışması (2026-12-20, 0.1.12):** `live.rs` +~50 satır (`NoWindow`, açık hata mesajı), 1 birim testi; `Derle.bat` dağıtıma `pdftouch-mcp.exe` koyar; yeni bağımlılık yok; ana oturum (Sonnet, ajansız).
- **MCP pencere içi HTTP (2026-12-20, 0.1.13):** boru (`pipe.rs`, `live.rs` köprüsü) silindi; `ui/src/httpgate.rs` ~80, `mcp/src/http.rs` +~120, durum çubuğu AI düğmesi + `Action::AiAccess`; `tests/httpgate.rs` 3 test; ana oturum (Sonnet, ajansız).
- **MCP izin sorusu + sürükle-bırak + açılış sürümü (2026-12-20, derlenmedi, kullanıcı derleyecek):** kapı varsayılan açık, belirteç yok, ilk gelen ajan için Allow/Deny sorusu + kalıcı izin listesi (`Setting::AiAllowed`, `Action::ForgetAiAllowed`); `window::Event::FileDropped` ile dosya bırakma (`Message::Dropped`, `open_files`); boş pencerede sürüm numarası. Denendi: `cargo check` + `tests/httpgate.rs`, `tests/actions.rs`; pencerede elle denenmedi.
- Bellek: boş pencere ~32 MB, 12 sayfalık belgeyle ~42 MB (çalışma kümesi).
- **Görünüm uyumu işi (2026-11-17):** app `src/` 16659, `.slint` 3375, `tests/` 6252 satır (`wc -l`); işin kendisi ~+250 satır (`Headless`, `screens.rs`, form satırları). Print penceresi 22 alan satırından ~14 satıra indi.
- **Görünüm uyumu oturumu (2026-11-17):** 4 ajan + ana oturum, `git diff --shortstat c7cdec2 HEAD`: 15 dosya, +453 / −129 satır (net ~+324). Ajan süreleri kabaca: ajan 1 ~15 dk duvar (~25 dk ajan süresi), ajan 2 ~37 dk, ajan 3 ~1,5 sa, ana oturum (doğrulama + DURUM) ~35 dk, bunun ~10 dk'sı `Derle.bat` (tam derleme). Sonrası: app `src/` 16.874, `.slint` 3.452, `tests/` 6.286 satır.
- **iced geçişi I1–I7 (2026-12-18):** `pdftouch-iced` `src/` 5.079 satır (testler içinde), `pdftouch-ui` `src/` 16.035 (çoğu Slint'ten taşındı); iced debug exe 45,7 MB (I5) → 49,3 MB (I7d); `--hizli` toplam 87 sn (I7d, testler dahil) ile 3 dk 38 sn (I6) arası; 5 ajan oturumu sırayla (Opus-low ve Sonnet-medium) + ana oturumda küçük işler.
- **iced penceresiz testler (2026-12-22):** `pdftouch-iced/src/testwindow*` ~430 satır test kodu; yeni bağımlılık yok; ana oturum (Sonnet, ajansız).
- **I8, Slint'in silinmesi (2026-12-18, `cf38daf`):** commit 46 dosya, +322 / −10.049 satır (`pdftouch-app` tek başına −7.692: `slintapp.rs` 2.614, `main.slint` 3.838; kalanı çoğu `Cargo.lock`). Test sayısı 869 → 864 (Slint'e bağlı 5 test gitti: `livewindow`, `screens`, 3 menü bloğu/slot testi; katman 5, ikon 2, menü 3 testi taşındı). `Derle.bat --hizli` 137 sn (testler dahil, artımlı). Debug exe 49,3 MB. **LTO'lu release exe 21,6 MB** (Slint `pdftouch.exe` ~26,6 MB: −5 MB); yalnızca `pdftouch-iced` release derlemesi 3 dk 44 sn (Slint'te tam release ~4 dk 50 sn). Bir ajan oturumu (Opus).
- **Açık kalemler, klavyeyle form, pencere denemesi (0.1.33–0.1.37, 2026-12-22):** `src/` +1333 / −244, `tests/` +618 / −4 satır; yeni bağımlılık yok; `Derle.bat --hizli`, release süresi ve boyutu ölçülmedi; ana oturum (Opus) + MCP okuma için bir Sonnet-medium ajan.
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
    Seçili nesne çizgisi kesikli değil (`Rectangle` kesik kenar bilmez); sekme sürükle-sırala yok.
    Diyaloglar pencere içinde kaplama (ayrı OS penceresi değil), Fusion'ın çerçeveli grup kutusu
    yerine kalın başlık, varsayılan düğme Fluent vurgu mavisi.
15. **Arama deseni** (`FindPattern`): Rust `regex` geri başvuru ve look-around bilmez (Python bulur,
    Rust "geçersiz desen" der); "Whole words" ile `(?i)` ortada kalınca Python 3.11+ hata verir, Rust
    arar. `karsilastir_arama.py` bilinen sapma sayar. (Türkçe i/İ/ı/I eşitliği ve `a|ab` sözcük
    sınırı Python gibi yapıldı.)
16. **Kesirli boyutlu sayfanın bitmap'i** (kenar × ölçek tam sayı değil): pypdfium2 bitmap'i
    `ceil` ile büyütüp sayfayı ona gerer; pdfium-render boyutu yuvarlar, açıklamalar kapalıyken de
    tam ölçekle (`FPDF_RenderPageBitmapWithMatrix`) çizer. En çok 1 piksel. Ayrıca Rust `Bitmap`'i
    RGB, Python'unki BGR (sözleşme; uygulama her yerde RGB okur). `karsilastir_bitmap.py` sayar.
17. **Şeridin sonundan aşağısı** (`Strip::place`, kaydırma çubuğuyla ulaşılamaz): Python son sayfanın
    başı (0), Rust sonu (1) der — bilerek (`tests/strip.rs`). `karsilastir_serit.py` sayar.
18. **Lastik bant, eni ya da boyu olmayan nesne** (tam yatay/dikey çizgi): Qt `QRectF.contains` böyle
    kutuyu hiç içermez, Python bantla seçemez; Rust seçer — bilerek. `karsilastir_gorunum.py` sayar.
19. **Sürükleme hayaleti** yalnızca seçili nesneleri gösterir (PDFium'da kopya sayfadan öteki
    nesneler silinip şeffaf zeminde çizilir, `render_objects`); Python sayfa resminden kesit alır,
    üstteki/alttaki nesneler de görünür. Bul çubuğu Python'daki gibi altta değil, araç çubuğunda.

20. **CMap kayıt sınırı** (`MAX_CMAP_CODES` = 1 Mi): `<00000000> <FFFFFFFF>` gibi `bfrange` Python'da
    dört milyar kayıt üretir (bellek biter), Rust `CMapError::TooManyCodes` döner (font yüklenmez).
    `/W` aralığı 0xFFFF'te kırpılır (iki baytlık kodun ötesi hiç sorulmaz): davranış aynı.
21. **Kırpmadan çıkan nesne** (`free_from_clips`): taşınan, döndürülen ya da boyutlandırılan nesne kendisini
    çerçeveleyen kırpmadan çıkarsa Rust o kırpmayı bırakır (`158d5fc`; Python'da nesne kırpmada kalır).
    2026-12-22'den beri üst üste binme sırasındaki yerinde kalır (öneri; kullanıcı itiraz ederse eskisi: en üste).
    İçerik orada güvenle bölünemiyorsa (`unclip.rs`) yine en üste çizilir.
22. **Yapıştırılan kaynağın adı** (`add_clip_resource`): dosyada içeriği birebir aynı görüntü/font varsa Rust onu
    kullanır; sayfada zaten varsa adı da kalır (`Im1`, eskiden `Im1_c1`). Yapıştırma geri alınınca eklediği kaynak
    dosyadan çıkar, adı boşalır. Python'la yeniden karşılaştırılmadı (2026-12-22; `karsilastir_clipboard.py` koşulmadı).
23. **Aynı nesnenin yeniden düzenlenmesi** (`PageEditor`): Python her taşımada, stilde ve opaklıkta yeni bir `q … Q`
    (metinde `Tm`, `gs`) ekler; Rust yalnızca ilkinde ekler, sonrakileri kendi yazdığına işler (matrisler çarpılır,
    en çok 10 ondalık). Geri al/yinele, nesne sayısının değişmesi ya da dosyanın yeniden açılması sonrası ilk düzenleme
    yine sarar. Python'la karşılaştırılmadı (2026-12-22; `karsilastir_editor.py` koşulmadı).

## A5'ten sonra düzeltilecek (Python'la aynı bırakıldı; ikisinde birlikte düzeltilmeli)

- `Name::to_pdf()` kaçış yapmıyor (`/A#20B` → `/A B`, iki belirteç).
- `cm`/`Tm` eksik işlenenle kısmi matris kuruyor (`1 2 3 cm` → `Matrix(1,2,3,1,0,0)`).
- `fmt_num` çok küçük sayıları sıfıra yuvarlıyor (`1e-9` → `0`, tekil matris).
- TJ dizisinde `true` sayı sayılıyor (zararsız).
- Adı ad olmayan `/BaseFont` (`(Arial)`): Python `rial`, Rust adsız.

Python projesinde kullanıcı isteğiyle tek rapor dosyası var (commit edilmedi):
`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\docs\RUST_GECISINDE_BULUNANLAR.md` — 5 doğrulanmış hata,
3 belirsiz davranış, her biri yeniden üretme komutuyla.

## Nasıl doğrulanır

```
Tam-Derle.bat                                 (hepsini yapar, programı açar, tuş beklemez)
python tools\karsilastir_<alan>.py %TEMP%\pdftouch-dogrulama
```
Betik listesi ve beklenen çıktılar `tools/README.md`'de; her biri `FARK YOK` (ya da bilinen sapma
+ `GERCEK FARK YOK`) demeli. `cargo` PATH'te değilse:
`$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
