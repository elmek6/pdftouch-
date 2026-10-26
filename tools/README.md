# Geçiş doğrulama betikleri

Bu betikler **geçici değil, geçişin güvenlik ağıdır**: her çekirdek modül Rust'a
taşındıktan sonra Python sürümüyle aynı sonucu verdiğini bunlar kanıtlar. Yol A bitene
(A5) kadar her aşamada çalıştırılır.

Her biri Python sürümünü **yalnızca okur** (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src`),
hiçbir şeyini değiştirmez. Sentetik girdiler üretir, iki tarafı aynı girdiyle çalıştırır
ve çıktıyı satır satır karşılaştırır. Float'lar ham bit, bayt dizileri hex olarak
basılır: karşılaştırma tam, ve hiçbir belge içeriği okunabilir değil (7. değişmez).

```
python tools\karsilastir_lexer.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_yorumlayici.py %TEMP%\pdftouch-dogrulama
python tools\karsilastir_editor.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_fontlar.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_objinfo.py    %TEMP%\pdftouch-dogrulama
python tools\karsilastir_truetype.py   %TEMP%\pdftouch-dogrulama
python tools\karsilastir_insert.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_clipboard.py %TEMP%\pdftouch-dogrulama
python tools\karsilastir_gomme.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_belge.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_arama.py     %TEMP%\pdftouch-dogrulama
```

Verilen klasöre vaka dosyaları yazılır (`corpus*`), sonra Rust tarafı
`cargo run --release --example dump_{tokens,objects,edits,fonts,objinfo,truetype,inserts,clips,gomme,belge}`
ile çağrılır (`dump_gomme` `pdftouch-pdf` crate'inde, `-p pdftouch-pdf` ile). Argüman
verilmezse geçerli klasör kullanılır — **proje klasörüne çöp bırakmamak için bir
geçici klasör ver.**

Beklenen çıktı:

```
karsilastir_lexer.py        -> "bilinen sapma (docs/DURUM.md): 2 satir" + "GERCEK FARK YOK"
karsilastir_yorumlayici.py  -> "FARK YOK"
karsilastir_editor.py       -> "FARK YOK"
karsilastir_fontlar.py      -> "bilinen sapma (docs/DURUM.md): 1050 satir" + "GERCEK FARK YOK"
karsilastir_objinfo.py      -> "FARK YOK"
karsilastir_truetype.py     -> "FARK YOK"
karsilastir_insert.py       -> "FARK YOK"
karsilastir_clipboard.py    -> "FARK YOK"
karsilastir_gomme.py        -> "bilinen sapma (docs/DURUM.md): 6 satir" + "GERCEK FARK YOK"
karsilastir_belge.py        -> "bilinen sapma (docs/DURUM.md): 10 satir" + "GERCEK FARK YOK"
karsilastir_arama.py        -> "bilinen sapma (docs/DURUM.md): 196 satir" + "GERCEK FARK YOK"
```

Bilinen sapmalar `docs/DURUM.md`'de listelidir ve lexer betiğindeki
`BILINEN_SAPMALAR` kümesinde adıyla duruyor; betik bunları ayrı sayar, gerçek fark
olarak saymaz. Gerçek bir fark çıkarsa vakanın içeriğini, Python satırını ve Rust
satırını yan yana basar.

`karsilastir_editor.py`, `karsilastir_fontlar.py`, `karsilastir_objinfo.py`,
`karsilastir_truetype.py`, `karsilastir_insert.py` ve `karsilastir_clipboard.py` için
`pikepdf` gerekir (Python
sürümünün ortamında kurulu); diğer ikisi yalnızca standart kütüphaneyle çalışır.

`karsilastir_fontlar.py` vakaları **blok blok** karşılaştırır (bilinen sapmada Rust
tek satır bastığı için satır sayısı değişir, diğer vakalar kaymaz). İki küçük
sözleşmesi var: (1) yüklenemeyen fontta yalnızca **başarısızlık** karşılaştırılır,
gerekçe değil — Python hangi istisnayı fırlatırsa onu saklıyor, Rust ise
`FontError` ile adlandırıyor; (2) Python tarafında `0..2^32` dışındaki kodlar
basılmaz, çünkü böyle bir kod hiçbir gösterme işleminden gelemez (Rust onları hiç
saklamıyor, bkz. `fonts.rs` içindeki `put_width`).

`karsilastir_objinfo.py` vakaları bir grafik durumu öneki ile bir çizimin çapraz
çarpımıdır (opaklık, çizilen nesnenin türünden bağımsız olmalı). Derlemde bilerek
olmayan iki şey var, ikisi de Python'u çökertir: sayı olmayan `/Width` ve sayı olmayan
`/ca`. Rust ikisini de bir görüntüleyicinin yaptığı gibi atlar; `docs/DURUM.md`'de
bilinen sapma olarak duruyorlar.

`karsilastir_truetype.py` fontlarını Python tarafındaki `tests/ttf_util.py` ile **kodla**
üretir (`build_ttf` / `build_ttc`); sistemden ya da dışarıdan hiçbir font okunmaz. Bozuk
vakalar bu fontların kırpılması ya da tek tek baytlarının değiştirilmesiyle kurulur.
Yüklenemeyen fontta yalnızca **başarısızlık** karşılaştırılır, gerekçesi değil.
`find_embedded`'in sayfa gezen kısmı ve yazılan sözlükler bu betikte değil,
`karsilastir_gomme.py`'de karşılaştırılır (B0/2'de geldi).

`karsilastir_insert.py` vakaları sayfa kurulumu x içerik akışı x ekleme işleminin çapraz
çarpımıdır. Sayfa kurulumları `/Fpe1`, `/Impe1` adlarını dolu bırakarak yeni kaynağın
doğru adı almasını da sınar. Sonuçta oluşan **bütün içerik akışı** hex olarak
karşılaştırılır; yüklenemeyen eklemede yalnızca hatanın türü (eksik glif mi, başka bir
düzenleme hatası mı) karşılaştırılır.

`karsilastir_clipboard.py` vakaları bir kaynak sayfa x bir işlem (aynı sayfaya bir kez /
üç kez yapıştır, öne getir, arkaya gönder, her hedef sayfaya yapıştır, kaynağı paylaşan
hedefe yapıştır) çarpımıdır; ayrıca çok nesneli kopyalar ve ikinci/üçüncü nesnenin
yeniden sıralanması. Her nesnenin tek başına kopyası, panoya giden gövde, kullanılan
kaynakların listesi, yapıştırmanın ürettiği nesne aralığı, **bütün** içerik akışı, sonraki
kaynak adları ve nesne türleri karşılaştırılır. İki sözleşmesi var: (1) başarısız işlemde
yalnızca **başarısızlık** karşılaştırılır, gerekçesi değil; (2) kaynakların PDF nesnesi
olarak kopyalanması (`copy_foreign`) ve panoya yazılıp okunması B0/B7 işi olduğu için
burada **hangi** kaynağın **hangi adı** aldığı karşılaştırılır. Dökümcünün sayfa modeli
Python'un `_alpha_state` kuralını birebir taklit eder (`/GSaN` yürü, eşleşeni yeniden
kullan, yoksa ekle) — yoksa üç kez yapıştırmada adlar ayrışır.

`karsilastir_gomme.py` (B0/2) iki şeyi karşılaştırır: (1) bir fontun boş bir PDF'e
gömülmesiyle **yazılan sözlük ağacı** — Type0 fontu, soyundan gelen CIDFont, font
tanımlayıcısı, `/FontFile2` ve `/ToUnicode` akışları, anahtarlar sıralanmış ve akışlar
çözülmüş olarak; (2) içinde zaten bir gömü olan 11 dosyada `find_embedded`'in cevabı
(işaret yok, eski sürümün işaret adı, bozulmuş `/Length1`, soyu olmayan Type0, Type1,
başka font, iki font, yalnızca ikinci sayfa, `/Pages`'ten miras). Fontlar `ttf_util.py`
ile kodla üretilir, vaka PDF'leri betikte pikepdf ile kurulur. Üç sözleşmesi var:
`/Length`, `/Filter` ve `/DecodeParms` karşılaştırılmaz (Rust font programını kendisi
sıkıştırıyor, pikepdf bunu kaydetmeye bırakıyor — önemli olan akışın baytları); nesne
numaraları karşılaştırılmaz, bulunan gömü `/BaseFont` + `/Length1` ile adlandırılır;
gömülemeyen fontta yalnızca başarısızlık karşılaştırılır. Bilinen sapma: tam sayı olan
`/ItalicAngle` Rust'ta tam sayı yazılır (DURUM.md'deki 9. sapma, 6 satır).

`karsilastir_belge.py` (B0/3) bir PDF ile bir **işlem listesini** iki tarafta da işler
(`NNNNN.pdf` + `NNNNN.txt`) ve her işlemden sonra belgenin bütün durumunu basar: sayfa
sayısı, her sayfanın içerik akışı (hex, bayt birebir), kutuları, `/Rotate`'i, sayfa
sürümü, belge bilgisi alanları, kirlilik, sürüm, epoch ve geri al/ileri al durumu.
17 vaka: düzenleme + geri al/ileri al, boş sayfa, silme, çoğaltma, taşıma, döndürme, üç
çapa, sığdırma, dönmüş sayfada kurulum, sayfa düzeni, belge bilgisi, mirasla gelen
kutular, karışık uzun senaryo. Dört sözleşmesi var: **PDFium yok** (render ve nesne
sınırları B0/4'te gelir, karşılaştırmaya girmez); başarısız işlemde yalnızca
başarısızlık karşılaştırılır; nesne numaraları ve dosya baytları karşılaştırılmaz
(DURUM.md'deki 8. sapma) ama içerik akışları bayt birebir karşılaştırılır; kutular dört
ondalığa yuvarlanır. Bilinen sapma: tam kopya iki sayfanın yer değiştirmesi
(DURUM.md'deki 12. sapma, 10 satır).

`karsilastir_render.py` (B0/4) PDFium'un gösterdiğini karşılaştırır: her sayfa için
görüntülenen boyut, aygıt matrisi, görünür nesnelerin türleri ve sınırları, bir de
sayfanın düzenlenebilir olup olmadığı (**1. değişmez**). Sonra 0. sayfa düzenlenip aynı
sayfa yeniden basılır — bu kaplama (overlay) yolu, yani sayfa kendi tek sayfalık
belgesinden gösterilir. 14 vaka kodla üretilir: karışık sayfa, üç sayfalı dosya, mirasla
gelen kutu, kırpma kutusu, üç dönme açısı, dönme+kırpma, boş sayfa, tek noktalı yol
(**2. değişmez**), 29 yollu sayfa, yalnızca metin, form XObject, geçiş (shading).
Gerçel sayılar ham bit. Üç sözleşmesi var: **bitmap karşılaştırılmaz** (iki taraf aynı
PDFium'u çağırıyor, ölçek ve biçim arayüzün kararı; karşılaştırılan şey geometri ve
nesne listesi); nesne numaraları ve dosya baytları karşılaştırılmaz (DURUM.md'deki 8.
sapma); Python tarafında `Document` Qt'siz kurulur.

```
python tools\karsilastir_render.py %TEMP%\pdftouch-dogrulama
```
Beklenen çıktı: `14 vaka, 273 satır` + `FARK YOK`. `vendor/pdfium.dll` gerekir.

`karsilastir_sayfa_araligi.py` `parse_page_range` için kodla üretilen aralıkları
1/3/50 sayfalı belgelerde karşılaştırır; başarılı sonuçlarda sayfa dizisi, başarısız
sonuçlarda yalnızca hata olup olmadığı kıyaslanır. Ayrıca `PageSize` ölçülerinin ham
bitlerini ve etiketlerini, `Anchor`/`InfoField` adlarını ve bilgi alanlarının PDF
anahtarlarını doğrular. U+001C–U+001F ile başlayan dört durum her sayfa sayısında
Python `str.strip()` ile Rust `str::trim()` farkı olarak bilinen sapma kümesinde
tutulur; PDF veya dış dosya kullanılmaz.

```
python tools\karsilastir_sayfa_araligi.py
```
Beklenen çıktı: `51 vaka, 66 satir` + `bilinen sapma (13. sapma): 12 satir, 12 vaka`
+ `GERCEK FARK YOK`.

## 2026-10-26'da eklenenler (avare işleri)

Altısı da betiğin başındaki "Contracts" bölümünde sözleşmesini yazar; Python tarafı Qt penceresi
açmaz. `--release` dökümcü kullanırlar (ilk çalıştırma derler).

`karsilastir_ayarlar.py` (AV-10, `pdftouch-settings` > `dump_ayarlar`): saklanan ayar adları Python
`settings.py`'nin enum'larından okunur; ortak adlar, harf büyüklüğü duyarsız arama (QSettings kayıt
defterinde büyük/küçük harf ayırmaz) ve ana pencerenin evet/hayır varsayılanları (iki kaynaktan
düzenli ifadeyle) karşılaştırılır. Yalnızca bir tarafta olan adlar bilinen fark: Python
`tabPlacement`, `findOptions`; Rust `theme`, `window`, `tabs`.

`karsilastir_yazdirma.py` (AV-9, `pdftouch-print` > `dump_yazdirma`): `select_pages`, `layout`
(dolayısıyla `grid`, `place`), `with_copies`, `render_scale`, `fmt_mm`; sabit tohumlu ~6.000 vaka.

`karsilastir_tek_sayfa.py` (AV-14, `pdftouch-pdf` > `dump_tek_sayfa`): Python `_single_page` bağsız
çağrılır, `pdfium.PdfDocument` baytları geri veren bir kukla ile değiştirilir; iki kopya pikepdf ile
yapı olarak (sayfa sözlüğü `/Parent`'sız, `/OCProperties`) karşılaştırılır. Python'un istisnası NONE
sayılır (çağıran tam yeniden yüklemeye düşer).

`karsilastir_bitmap.py` (AV-15, `pdftouch-pdfium` > `dump_bitmap`): `karsilastir_render.py`'nin
vakaları + açıklamalı sayfa × ölçek {0,5, 1, 2} × açıklama açık/kapalı + düzenleme sonrası kaplama;
satır dolgusu hariç FNV-1a. Rust `Bitmap` RGB, Python BGR: dökümcü BGR sırasıyla hash'ler.
`PDFTOUCH_RAW=<klasör>` ile ham pikseller de yazılır. Bilinen sapma: 16. (kesirli boyut).

`karsilastir_gorunum.py` (AV-16, `pdftouch-app` > `dump_gorunum`): `PageView`'ün yöntemleri bağsız
olarak `_dev`, `doc.layout`, `zoom` vb. taşıyan bir `SimpleNamespace` üzerinde çağrılır (yalnızca
QtCore değer tipleri). Python matrisi kenar boşluğu 0 ile kurulur. Bilinen sapma: 18. (lastik bant).

`karsilastir_serit.py` (AV-17, `pdftouch-app` > `dump_serit`): `PageStrip` yöntemleri sahte görünüm
ve kaydırma çubuğu ile; `thumbnails._fit`. Kaydırma konumu Qt'de tamsayı: Rust değeri kesilerek
karşılaştırılır. Bilinen sapma: 17. (şeridin sonundan aşağısı).

```
python tools\karsilastir_ayarlar.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_yazdirma.py    %TEMP%\pdftouch-dogrulama
python tools\karsilastir_tek_sayfa.py   %TEMP%\pdftouch-dogrulama
python tools\karsilastir_bitmap.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_gorunum.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_serit.py       %TEMP%\pdftouch-dogrulama
```

## Son doğrulama turu (2026-10-26, AV-11)

19 betik sırayla çalıştırıldı (`%TEMP%\pdftouch-dogrulama`); tümü `exit=0`. Bilinen sapmalar
ayrı sayılmıştır, gerçek fark yoktur. Toplam süre ~10 dk.

| Betik | Karşılaştırılan derlem | Sonuç |
|---|---:|---|
| `karsilastir_arama.py` | 8.488 vaka | 196 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_ayarlar.py` | 20 ortak ad, 56 arama, 2 varsayılan | 5 tek taraflı ad (bilinen); **GERCEK FARK YOK** |
| `karsilastir_belge.py` | 17 vaka / 633 satır | 10 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_bitmap.py` | 15 vaka / 204 satır | 10 bilinen sapma satırı (16.); **GERCEK FARK YOK** |
| `karsilastir_clipboard.py` | 198 vaka / 1.095 satır | **FARK YOK** |
| `karsilastir_editor.py` | 1.100 senaryo / 5.786 satır | **FARK YOK** |
| `karsilastir_fontlar.py` | 1.404 vaka / 24.588 satır | 1.050 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_gomme.py` | 7 font + 11 vaka / 304 satır | 6 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_gorunum.py` | 82.563 vaka | 309 bilinen sapma satırı (18.); **GERCEK FARK YOK** |
| `karsilastir_insert.py` | 1.560 vaka / 4.460 satır | **FARK YOK** |
| `karsilastir_lexer.py` | 3.863 vaka / 10.399 satır | 2 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_objinfo.py` | 858 vaka / 880 satır | **FARK YOK** |
| `karsilastir_render.py` | 14 vaka / 273 satır | **FARK YOK** |
| `karsilastir_sayfa_araligi.py` | 51 vaka / 66 satır | 12 bilinen sapma satırı (13.); **GERCEK FARK YOK** |
| `karsilastir_serit.py` | 4.680 vaka | 32 bilinen sapma satırı (17.); **GERCEK FARK YOK** |
| `karsilastir_tek_sayfa.py` | 15 vaka, 19 sayfa / 266 satır | **FARK YOK** |
| `karsilastir_truetype.py` | 46 vaka / 580 satır | **FARK YOK** |
| `karsilastir_yazdirma.py` | 3.025 `fmt_mm` + 6.049 yerleşim / 30.591 satır | **FARK YOK** |
| `karsilastir_yorumlayici.py` | 4.069 vaka / 14.046 satır | **FARK YOK** |
