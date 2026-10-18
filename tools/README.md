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
```

Verilen klasöre vaka dosyaları yazılır (`corpus*`), sonra Rust tarafı
`cargo run --release --example dump_{tokens,objects,edits,fonts,objinfo,truetype,inserts,clips}`
ile
çağrılır. Argüman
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
`find_embedded`'in sayfa gezen kısmı PDF nesne modeli istediği için derlemde yok; kuralı
Rust'ta `Type0Embedding::matches` olarak duruyor ve birim testleriyle korunuyor.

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

## Son doğrulama turu (2026-10-18)

Sekiz betik sırasıyla çalıştırıldı; tümü `exit=0` ile tamamlandı. Bilinen sapmalar ayrı
sayılmıştır, gerçek fark yoktur.

| Betik | Karşılaştırılan derlem | Sonuç |
|---|---:|---|
| `karsilastir_lexer.py` | 3.863 vaka / 10.399 satır | 2 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_yorumlayici.py` | 4.069 vaka / 14.046 satır | **FARK YOK** |
| `karsilastir_editor.py` | 1.100 senaryo / 5.786 satır | **FARK YOK** |
| `karsilastir_fontlar.py` | 1.404 vaka / 24.588 satır | 42 vakada 1.050 bilinen sapma satırı; **GERCEK FARK YOK** |
| `karsilastir_objinfo.py` | 858 vaka / 880 satır | **FARK YOK** |
| `karsilastir_truetype.py` | 46 vaka / 580 satır | **FARK YOK** |
| `karsilastir_insert.py` | 1.560 vaka / 4.460 satır | **FARK YOK** |
| `karsilastir_clipboard.py` | 198 vaka / 1.095 satır | **FARK YOK** |
