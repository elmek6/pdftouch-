# PDF Touch+ — ajan talimatları (tek kaynak; her oturumda ve her agent'ta okunur)

Foxit PDF Editor (2009) benzeri, Windows için masaüstü PDF nesne düzenleyicinin **Rust
sürümü**. `C:\DEPO-1\FIXED\pl\Phyton\PDFTouch` içindeki Python/PySide6 sürümünün
yeniden yazımı. Amaç yalnızca bir program değil, **geçişin maliyetini ölçmek** de:
bu yüzden sayılar (satır, süre, boyut) `docs/DURUM.md > Maliyet`'e yazılır.

`.claude/CLAUDE.md` yalnızca bu dosyayı içe aktarır. **Talimatı yalnızca burada düzenle.**

## Okuma sırası

1. **Bu dosya** (kurallar, öncelik, katmanlar, değişmezler).
2. **`docs/DURUM.md`** — nerede kaldığımız, ne doğrulandı, sıradaki iş, açık kalemler.
3. `tools/README.md` — Python ile karşılaştırma betikleri (güvenlik ağı).

## Öncelik sırası (çatışmada üstteki kazanır)

1. **Kullanıcının verisi ve sınırları.** Kişisel veri basılmaz, proje klasörü dışına
   izinsiz çıkılmaz, Python klasörüne yazılmaz.
2. **Asla çökme.** Bozuk bir PDF programı düşüremez; hata `Result` ile döner, sayfa
   salt okunur gösterilir. Özellik işinden önce gelir. (Bkz. "Çökmeme kuralları")
3. **Yedi değişmez** (aşağıda). Bozulursa hiçbir özellik değerli değildir.
4. **Python ile aynı sonuç.** Rust çekirdek, Python çekirdekle birebir aynı davranır;
   sapma yalnızca `DURUM.md > Bilinen sapmalar`'a yazılırsa kabul edilir.
5. **Katman kuralı** ve tip güvenliği (aşağıda).
6. Görünüm ve cila.

## Katmanlar (`crates/pdftouch-iced/tests/layers.rs` zorlar — `Debug.bat` ve `Tam-Derle.bat` içinde koşar)

Bir crate yalnızca **kendinden alt** katmandaki crate'lere bağlanabilir. Yeni crate
eklemek kullanıcı kararıdır ve ekleyen kişi test dosyasındaki katman tablosunu da günceller.

| Katman | Crate | İçerik | Dış bağımlılık |
|---|---|---|---|
| L0 | `pdftouch-core` | lexer, kinds, matrix, interpreter, editor, fonts, insert, clipboard | **yok** (sıfır) |
| L0 | `pdftouch-print` | yazdırma yerleşim aritmetiği | yok |
| L0 | `pdftouch-settings` | tipli ayar anahtarları | yok |
| L1 | `pdftouch-pdf` | `lopdf` üstünde nesne modeli, font gömme, görüntü | `lopdf`, `png`, `image` |
| L2 | `pdftouch-doc` | belge katmanı: sayfa işlemleri, geri alma, sürüm sayaçları | `lopdf` |
| L3 | `pdftouch-pdfium` | PDFium render (`Viewer` trait'ini doldurur), arama | `pdfium-render`, `regex` |
| L3 | `pdftouch-ocr` | Windows OCR (`Windows.Media.Ocr`) arkasında düz fonksiyon: piksel → satır/kelime kutuları, kutulardan sayfa yerleşimi; PDF ve arayüz bilmez | `windows` (yalnızca bu crate; yalnızca gereken features) |
| L3.5 | `pdftouch-mcp` | MCP sunucusu (kütüphane, ayrı exe yok: JSON-RPC, pencerenin HTTP kapısından, yalnızca 127.0.0.1; kapıyı bu crate'in `http` modülü çalıştırır); iced/rfd/winit bilmez | `serde`, `serde_json`, `sha2`, `getrandom` (HTTP belirteci; yalnızca bu crate; kullanıcı kararı 2026-12-20), `png` |
| L3.8 | `pdftouch-ui` | pencere kütüphanesi bilmeyen arayüz mantığı: `action`, `menu`, `shell/`, `view`, `controller`, `dialogform`, `gesture`, `panelstate`, `printform`, `store`, `live`, `httpgate`, `filedialog` (diyalog trait'i) ...; iced/winit/rfd bilmez | `png`, `clipboard-win`, `windows-sys` (yalnızca bu crate ve L4) |
| L4 | `pdftouch-iced` | arayüz, ikili **`pdftouch.exe`** (iced; 2026-12-18'de Slint'in yerini aldı, `docs/ICED_GECIS.md`): `pdftouch-ui` üstünde; yalnızca burası iced bilir; canlı kipte `pdftouch-mcp` köprüsünü dinler; `headless.rs` pencere açmadan PNG çizer (testlerde) | `iced`, `rfd`, `winresource` (yalnızca build.rs: exe ikonu); test için `iced_tiny_skia`, `png` |

Kurallar:
- **Arayüz kütüphanesi (`iced`, `winit`, `rfd`; eskiden `eframe`/`egui`, sonra `slint`) yalnızca L4'te.**
  Aşağıda hiçbir şey çizim kütüphanesi bilmez; arayüzü değiştirmek (egui → Slint → iced gibi) L4'ü
  değiştirmek demektir, çekirdeğe dokunmaz.
- `pdfium-render` yalnızca `pdftouch-pdfium`'da. `pdftouch-core` **sıfır bağımlılıkta** kalır.
- Aynı ayrım crate düzeyinde: `action`, `menu`, `shell`, `view` gibi modüller `pdftouch-ui`'dedir,
  pencere kütüphanesi bilmez ve pencerisiz test edilir; iced'i yalnızca `pdftouch-iced` bilir.
  Görünüm denetimi pencere açmadan: `pdftouch-iced/src/headless.rs` PNG çizer (ekran resmi yok). Dosya diyaloğu `pdftouch_ui::filedialog` üzerinden istenir, `rfd` L4'tedir.
- **Her şey bir komut:** kullanıcıya görünen her davranış `Action` verisidir (etiket,
  ipucu, tuşlar, ikon, `Availability`). Menü, araç çubuğu, kısayol ve Help > Shortcuts
  aynı listeden okunur; birbirinden sapamaz. Programatik çağrı hiçbir zaman diyalog açmaz.

## Kullanıcı kararları (tartışmaya kapalı; yalnızca kullanıcı değiştirir)

1. **Python projesi ve klasörü olduğu gibi kalır** — çalışan yedek. Oraya **yalnızca kullanıcı
   isterse** yazılır (2026-10-21: sekme şeridi + View/Edit kipi Python'a da uygulandı, commit
   edilmedi); PyO3 köprüsü **yok**. Aksi halde sadece **okunur**.
2. **Arayüz: saf Rust** — iced (`wgpu` + `tiny-skia` yedek; 2026-12-17 kararıyla Slint'in
   yerini aldı, Slint 2026-12-18'de silindi; Slint de 2026-10-26'da egui'nin yerini almıştı), dosya
   diyalogları `rfd`.
3. **Aşamalı**: her aşama sonunda çalışan program + yerel commit.
4. Doğrulama: Rust çekirdek, Python çekirdekle **aynı sonucu** vermeli. Karşılaştırma
   betikleri `tools/`'ta; geçici çıktılar scratchpad'e.
5. Bir parça bilinçli olarak sonraya bırakılabilir (B0/2b gibi); bırakılan şey
   `DURUM.md > Açık kalemler`'e yazılır, sessizce unutulmaz.

## Çalışma kuralları

- Kullanıcıyla **Türkçe** konuş. Raporları sohbette ver, harici sayfa/doküman açma.
- **Proje klasörü dışına izinsiz erişme.** İzinli tek istisna: Python sürümünü **okumak**.
  Başka klasörde arama, "test için gerçek PDF bulma", dışarıdan font arama **YASAK**.
  Örnek PDF gerekiyorsa kodla üret. Tam ekran görüntüsü alma; yalnızca uygulamanın penceresi.
- **Kişisel veri:** Python tarafındaki `tests/data/DHL01.pdf` ve `ss/` içeriği ekrana/çıktıya
  **basılmaz**; testlerde metin **hash** ile karşılaştırılır. Bu depoya kopyalanmaz (`.gitignore`).
- **Sürüm:** derleme gerektiren her değişiklikte (commit başına bir kez) `Cargo.toml > [workspace.package] version` son hanesi bir artırılır (kullanıcı kararı 2026-12-18; 0.1.1'den başladı).
- Her tamamlanmış adımdan sonra testler + **yerel git commit** (Türkçe mesaj). Push yok, uzak depo yok.
- Arayüz Foxit sırasını izler (File, Edit, Object, Document, View, Filter, Window, Help).
  **Arayüz dili basit İngilizce**; sohbet ve commit mesajları Türkçe. Birim: sayfa/yazdırma mm, nesne konumları pt.
- İkonlar: FatCow Farm-Fresh (CC-BY 3.0), `assets/icons/`; atıf `assets/icons/LICENSE.txt` ve
  Help > About'ta. Foxit'in kendi ikonlarını kopyalama (telif). İnternetten indirme yok;
  ikon dosyalarını kullanıcı koyar.
- **Tip güvenliği (6. değişmez):** string anahtar yok. Sabit küme → `enum`, çok değer →
  `struct`. String yalnızca dış biçimlerde: PDF operatörleri/anahtarları, glif adları, TTF
  tablo etiketleri, kayıt defteri/dosya anahtar adları.
- Köke yeni dosya koyma (`AGENTS.md`, `Tam-Derle.bat`, `Debug.bat`, `Cargo.toml/.lock`, `.gitignore` dışında).
  Geçici dosyalar scratchpad'e.
- Belgelerde **bayatlayan sayı yazma**: test sayısını `Debug.bat` söyler. Gerekiyorsa tarih
  ver ("2026-10-20'de 411"). Biten işin anlatısı DURUM'da **tek satır**; ayrıntı commit'te.

## Çökmeme kuralları (ikinci öncelik)

- Üretim kodunda `unwrap()`, `expect()`, `panic!`, `unreachable!`, dizi indeksi ile
  **girdiye bağlı** erişim yok: `get()`, `?`, `Result`. Testlerde serbest.
  Mevcut ihlaller borçtur: `DURUM.md > Açık kalemler`'de listelenir; yeni kod ihlal eklemez.
- **Girdi düşmandır.** PDF dosyası, içerik akışı, font, pano verisi bozuk olabilir.
  Sayılar sonlu mu, boyutlar sınırlı mı (`MAX_STREAM`, `MAX_OVERLAYS` gibi üst sınırlar),
  özyineleme derinliği sınırlı mı diye bak. Bozuk sayfa: boş + salt okunur göster.
- `unsafe` yalnızca PDFium/Windows FFI sınırında, `unsafe_op_in_unsafe_fn = deny`.
- Bozuk girdi bulursan **regresyon testini** ilgili alanın mevcut test dosyasına ekle.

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
6. **String anahtar yasağı.** (Yukarıdaki tip güvenliği kuralı.)
7. **Kişisel veri** yukarıdaki kuralda.

## Bir aşama ne zaman "bitti" sayılır

Hepsi doğru olmadan commit "bitti" demez:
1. `Tam-Derle.bat` baştan sona temiz (fmt + clippy `-D warnings` + test + release + **katman testi**).
2. Aşamanın getirdiği komutlar `Availability::Ready` ve `tests/actions.rs` bunu tek tek tutuyor.
3. Python karşılığı olan her davranış için karşılaştırma betiği `FARK YOK` diyor
   (ya da sapma `DURUM.md > Bilinen sapmalar`'da).
4. Değişmezlerden etkilenenler (1, 2, 4 genelde) yeniden doğrulandı.
5. `DURUM.md`: aşama satırı + commit numarası, "Sıradaki adımlar", "Maliyet" satırı güncel.
6. Program gerçekten açılıp denendi (yalnızca testler yetmez; arayüz işinde pencere denenir).

## Paralel agent'lar

Aynı anda tek ajan çalışır; iki agent aynı işe girmez. Ajan yalnızca iş tanımındaki dosyalara
dokunur; ana oturumun arayüz dosyalarına (`crates/pdftouch-iced/src/`) iş tanımı açıkça istemedikçe dokunmaz.

## Çalıştırma

```
Tam-Derle.bat                            # kullanıcı bunu çift tıklar (hepsini yapar)
cargo test                               # Rust testleri (katman testi dahil)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
Kullanıcı komut satırı kullanmak istemiyor. **İki betik, tek çıktı klasörü (kullanıcı kararı 2026-12-23):**
- **`Tam-Derle.bat`** (kullanıcı): denetim + testler + release (LTO, crt-static). Tek çıktı **`Portable\`** (exe + `pdfium.dll` +
  lisanslar); klasör başka yere kopyalanınca çalışır. Başka çıktı klasörü eklenmez. `vendor/pdfium.dll` eksik ya da
  eskiyse durur (`vendor/` git'e girmez, öteki bilgisayarda elle güncellenir). Aşama "bitti" demeden önce koşar.
  Ajan: `cmd //c ".\Tam-Derle.bat --qe < nul"` (yeni pencere yok, program açılmaz; açık `pdftouch.exe`'yi kapatır).
- **`Debug.bat`** (ajan denemeleri hep bununla): aynı denetim + testler, `target\debug\pdftouch.exe`; `Portable\`'a dokunmaz.
  `cmd //c ".\Debug.bat < nul"`.

İkisi de sonda `tools/target_temizle.ps1` ile kullanılmayan derleme artıklarını siler (kullanıcı isteği 2026-12-18).
Hiçbiri tuş beklemez (kullanıcı kararı 2026-10-25); `pause` eklenmez. Çift tıklanan `Tam-Derle.bat` kendini QuickEdit kapalı
yeni pencerede başlatır (pencereye tıklamak çıktıyı dondurmasın).
Ajan ortamında `NoDefaultCurrentDirectoryInExePath=1` olduğundan betiğin başına `.\` koy.
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
Uzun komutlara `timeout 90` ekle.

## Klasör düzeni

```
AGENTS.md             # bu dosya (tek talimat kaynağı); .claude/CLAUDE.md buna işaret eder
Tam-Derle.bat         # kullanıcının çift tıkladığı tek giriş (çıktı: Portable/)
Debug.bat             # ajanın denemesi (debug exe)
Cargo.toml / .lock    # workspace (resolver 3, edition 2024, paylaşılan lint'ler)
crates/               # katmanlar yukarıdaki tabloda
docs/                 # DURUM.md (önce bunu oku), MCP.md, iş tanımları
tools/                # Python ile karşılaştırma betikleri (geçişin güvenlik ağı)
vendor/               # pdfium.dll (git dışı)
assets/icons/         # FatCow ikonları (kullanıcı koyar) + LICENSE.txt
assets/app/           # program ikonu (pdftouch.ico: Python sürümünün ikonu, build.rs gömer)
```

## Bilinen sınırlar (Python sürümünden devralınan, kullanıcıya söylendi)

- Alt küme fontlarda yalnızca belgede zaten bulunan karakterler yazılabilir.
- Kopyalanan nesne etiketlemeyi (marked content) ve metin kırpmasını (Tr 4-7) taşımaz.
- Pano: nesneler PDFTouch biçimi + düz metin + tek görüntünün pikselleri. Çizim/dikdörtgen
  için resim konmaz (kullanıcı kararı). Yapıştırma sırası: PDFTouch nesneleri > görüntü > metin.
- PDFium'un açamadığı sayfalar boş ve salt okunur gösterilir.
