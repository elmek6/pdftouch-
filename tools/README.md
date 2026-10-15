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
```

Verilen klasöre vaka dosyaları yazılır (`corpus*`), sonra Rust tarafı
`cargo run --release --example dump_{tokens,objects,edits,fonts}` ile çağrılır. Argüman
verilmezse geçerli klasör kullanılır — **proje klasörüne çöp bırakmamak için bir
geçici klasör ver.**

Beklenen çıktı:

```
karsilastir_lexer.py        -> "bilinen sapma (docs/DURUM.md): 2 satir" + "GERCEK FARK YOK"
karsilastir_yorumlayici.py  -> "FARK YOK"
karsilastir_editor.py       -> "FARK YOK"
karsilastir_fontlar.py      -> "bilinen sapma (docs/DURUM.md): 1050 satir" + "GERCEK FARK YOK"
```

Bilinen sapmalar `docs/DURUM.md`'de listelidir ve lexer betiğindeki
`BILINEN_SAPMALAR` kümesinde adıyla duruyor; betik bunları ayrı sayar, gerçek fark
olarak saymaz. Gerçek bir fark çıkarsa vakanın içeriğini, Python satırını ve Rust
satırını yan yana basar.

`karsilastir_editor.py` ve `karsilastir_fontlar.py` için `pikepdf` gerekir (Python
sürümünün ortamında kurulu); diğer ikisi yalnızca standart kütüphaneyle çalışır.

`karsilastir_fontlar.py` vakaları **blok blok** karşılaştırır (bilinen sapmada Rust
tek satır bastığı için satır sayısı değişir, diğer vakalar kaymaz). İki küçük
sözleşmesi var: (1) yüklenemeyen fontta yalnızca **başarısızlık** karşılaştırılır,
gerekçe değil — Python hangi istisnayı fırlatırsa onu saklıyor, Rust ise
`FontError` ile adlandırıyor; (2) Python tarafında `0..2^32` dışındaki kodlar
basılmaz, çünkü böyle bir kod hiçbir gösterme işleminden gelemez (Rust onları hiç
saklamıyor, bkz. `fonts.rs` içindeki `put_width`).
