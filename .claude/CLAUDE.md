# PDF Touch+ — proje notları (her oturumda okunur)

Foxit PDF Editor (2009) benzeri, Windows için masaüstü PDF nesne düzenleyicinin **Rust
sürümü**. `C:\DEPO-1\FIXED\pl\Phyton\PDFTouch` içindeki Python/PySide6 sürümünün
yeniden yazımı.

**Oturuma başlarken önce `docs/DURUM.md`'yi oku** — nerede kaldığımız, ne doğrulandığı
ve sıradaki iş orada; açık kalemler ve bilinen sapmalar da aynı dosyada. Kalan
aşamaların şartnamesi: **docs/RUST_GECIS.md** (iş emri), paralel agent'lara
verilebilecek küçük işler: **docs/avare.md**, doğrulama betikleri: **tools/README.md**.

## Kullanıcı kararları (2026-10-15, tartışmaya kapalı)

1. **Python projesi ve klasörü olduğu gibi kalır** — çalışan yedek. Oraya **hiç dokunulmaz**:
   dosya değiştirme, `Derle.bat`'a ekleme, PyO3 köprüsü **yok**. Sadece **okunur** (kaynak
   olarak). Tüm proje Rust'a geçirilir.
2. **Arayüz: saf Rust** — `eframe` + `egui`, dosya diyalogları `rfd`. (Şartname Bölüm 3.)
3. **Aşamalı**: her aşama sonunda çalışan program + yerel commit. Kullanıcı istediği aşamada durabilir.
4. Doğrulama: Rust çekirdek, Python çekirdekle **aynı sonucu** vermeli. Karşılaştırma
   betikleri scratchpad'e yazılır, depoya girmez.

## Kullanıcı ve çalışma kuralları

- Kullanıcıyla **Türkçe** konuş. Raporları sohbette ver, harici sayfa/doküman açma.
- **Proje klasörü dışına izinsiz erişme.** İzinli tek istisna: Python sürümünü **okumak**.
  Başka klasörde arama, "test için gerçek PDF bulma", dışarıdan font arama **YASAK**.
  Örnek PDF gerekiyorsa kodla üret. Tam ekran görüntüsü alma; yalnızca uygulamanın penceresi.
- **Kişisel veri:** Python tarafındaki `tests/data/DHL01.pdf` ve `ss/` içeriği ekrana/çıktıya
  **basılmaz**; testlerde metin **hash** ile karşılaştırılır. Bu depoya kopyalanmaz (`.gitignore`).
- Her tamamlanmış adımdan sonra testler + **yerel git commit** (Türkçe mesaj). Push yok, uzak depo yok.
- Arayüz Foxit sırasını izler (File, Edit, Object, Document, View, Filter, Window, Help).
  **Arayüz dili basit İngilizce**; sohbet ve commit mesajları Türkçe. Birim: sayfa/yazdırma mm, nesne konumları pt.
- İkonlar: FatCow Farm-Fresh (CC-BY 3.0), `assets/icons/`; atıf `assets/icons/LICENSE.txt` ve
  Help > About'ta. Foxit'in kendi ikonlarını kopyalama (telif).

## Klasör düzeni

```
Derle.bat             # kullanıcının çift tıkladığı tek giriş: fmt + clippy + test + release
Cargo.toml            # workspace (resolver 3, edition 2024, paylaşılan lint'ler)
Cargo.lock            # commit edilir, sürümler sabit
crates/pdftouch-core/ # Qt'siz çekirdek (lexer, kinds, matrix, interpreter, editor, ...)
docs/                 # DURUM.md (önce bunu oku), RUST_GECIS.md, avare.md
tools/                # Python ile karşılaştırma betikleri (geçişin güvenlik ağı)
vendor/               # pdfium.dll (git dışı, B0'da gelir)
```
Köke yeni dosya koyma (Derle.bat, Cargo.toml/.lock, .gitignore dışında). Geçici dosyalar scratchpad'e.

## Çalıştırma

```
Derle.bat                                # kullanıcı bunu çift tıklar (hepsini yapar)
cargo test                               # Rust testleri
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
Kullanıcı komut satırı kullanmak istemiyor: her değişiklikten sonra `Derle.bat` çalışmalı.
Arayüz (Yol B) gelene kadar `.exe` yok; `Derle.bat` bunu söyler ve kısayol üretmez.
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
Uzun komutlara `timeout 90` ekle.

## Korunması ZORUNLU değişmezler (şartname Bölüm 5 — acıyla kazanıldı)

1. **PDFium nesne sırası.** Yorumlayıcı görünür nesneleri PDFium `get_objects` ile **birebir
   aynı sırada** çıkarmalı; bozulursa sayfa salt-okunur olur.
2. **Tek noktalı yollar.** PDFium `"x y m S"`'yi nesne saymaz; yorumlayıcı da saymaz.
3. **Metin opaklığı.** Metin BT/ET içindedir, `q`/`Q` metnin içine konamaz. Opaklık yeni bir
   `gs` + eski değeri geri yükleyen ikinci `gs` ile yapılır.
4. **Önbellek anahtarı `page_version(page)`.** Tek sayfa düzenlemesi yalnızca o sayfayı
   geçersiz kılar; sayfa işlemleri `epoch`'u artırır.
5. **Sayfa işleminden sonra editörler yeniden oluşturulur**; eski `PageEditor` referansı
   tutulmaz. `PageEditor.original` her commit'te güncellenir (ilk dosya içeriği değildir).
6. **String anahtar yasağı.** Sabit küme → `enum`, çok değer → `struct`. String yalnızca dış
   biçimlerde: PDF operatörleri/anahtarları, glif adları, TTF tablo etiketleri.
7. **Kişisel veri** yukarıdaki kuralda.

## Bilinen sınırlar (Python sürümünden devralınan, kullanıcıya söylendi)

- Alt küme fontlarda yalnızca belgede zaten bulunan karakterler yazılabilir.
- Kopyalanan nesne etiketlemeyi (marked content) ve metin kırpmasını (Tr 4-7) taşımaz.
- Pano: nesneler PDFTouch biçimi + düz metin + tek görüntünün pikselleri. Çizim/dikdörtgen
  için resim konmaz (kullanıcı kararı). Yapıştırma sırası: PDFTouch nesneleri > görüntü > metin.
- PDFium'un açamadığı sayfalar boş ve salt okunur gösterilir.
