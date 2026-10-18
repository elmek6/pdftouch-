# Avare işler — paralel çalışan agent'lara verilebilecek, ana iskeleti bloklamayan kalemler

Bu dosya, **ana iskeleti yazan oturumla çakışmayan** işleri tutar. Her kalem kendi
dosyalarında çalışır; biri bitince buradaki durumu `bitti` yapıp commit'ler.

**Ana oturum şu an B0'ı yazıyor** (belge katmanı: `lopdf` + `pdfium`). Aşağıdaki
"dokunulmaz" listesindeki dosyalar ana oturumun elindedir.

## Her avare agent'ın uyacağı kurallar

1. Önce `.claude/CLAUDE.md` + `docs/DURUM.md` okunur. Türkçe konuşulur, commit mesajı Türkçe.
2. **Push yok**, uzak depo yok. İş bitince `Derle.bat`'ın yaptığını elle doğrula:
   `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
   `cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
3. Proje klasörü dışına erişme. **Tek istisna:** `C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`'u
   **okumak**. Dışarıdan font/PDF/ikon **indirme yasak**; örnek gerekiyorsa kodla üret.
4. 6. değişmez geçerli: string anahtar yok — sabit küme `enum`, çok değer `struct`.
5. Bir işi almadan önce buradaki satırını `alındı (<kısa ad>)` yap ve commit'le; böylece
   iki agent aynı işe girmez.
6. **Dokunulmaz (ana oturumun elinde):** `crates/pdftouch-pdf/**`, `crates/pdftouch-doc/**`,
   `crates/pdftouch-core/src/editor.rs`, `.../interpreter.rs`, `.../clipboard.rs`,
   `.../insert.rs`, `.../truetype.rs`, `docs/DURUM.md`, `docs/SONRAKI_OTURUM.md`.
   `Cargo.toml`'un `members` satırına ekleme yapmak gerekirse **yalnızca o satır** değişir.

## İşler

| No | İş | Durum | Çakışma riski |
|---|---|---|---|
| AV-1 | B6 yazdırma yerleşimi (`printing.py` → `crates/pdftouch-print`) | **bitti** | yok |
| AV-2 | B5 ayar anahtarları (`settings.py` → `crates/pdftouch-settings`) | **bitti** | yok |
| AV-3 | Sayfa aralığı + kâğıt boyu enum'ları (`pagerange.rs`) | **bitti** | `lib.rs`'te tek satır |
| AV-4 | Sekiz karşılaştırma betiğini çalıştır, raporu `tools/README.md`'ye işle | **bitti** | yok |
| AV-5 | `assets/icons/` iskeleti ve atıf metni (indirme yok) | **bitti** | yok |
| AV-6 | Python testlerinin taşınabilirlik envanteri | **bitti** | yok |

---

### AV-1 — B6 yazdırma yerleşimi (en değerli avare iş)

**Ne:** `C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\pdfedit\ui\printing.py` (198 satır) içindeki
**Qt'siz** yerleşim aritmetiği birebir Rust'a çevrilir. `print_document()` Qt'ye dokunduğu
için **taşınmaz** (o B6'nın ikinci yarısı, `windows` crate ile ana oturumda).

**Nereye:** yeni crate `crates/pdftouch-print/`, bağımlılık **sıfır**
(`pdftouch-core`'a bile gerek yok; gerekirse yalnızca `matrix`).

**Taşınacaklar:** `RangeMode`, `Subset`, `Scaling` (+ `Scale` birleşimi → Rust'ta
**veri taşıyan enum**: `Scale::Fit` / `Scale::None` / `Scale::Shrink` / `Scale::Zoom(f64)`
— `Union[Scaling, float]` için ayrı alan **açmayın**, 4. kullanıcı kararı), `PrintOptions`,
`Fit` ve sayfa→yaprak yerleşim hesabı, `ARRANGE = (1, 2, 4, 6, 9)`.

**Testler:** `src\tests\test_printing.py` içindeki Qt'siz sayfa seçimi, yerleştirme,
n-up, kopya, ölçek ve konum vakaları `cargo test`'e çevrilir. Qt yazıcısı, iletişim kutusu
ve Windows sürücü sınayan vakalar `print_document()` gibi bu crate'in kapsamı dışındadır.
Test adları bu depodaki alışkanlığı izler:
cümle gibi, İngilizce (`a_page_larger_than_the_paper_only_shrinks`).

**Bitti sayılma ölçütü:** bütün Qt'siz yerleşim vakalarının Rust karşılığı geçiyor,
`clippy -D warnings` temiz. Karşılaştırma betiği (`tools/karsilastir_*.py`) **bu iş için
gerekmez**; Python'ın Qt tabanlı yazdırma vakaları Qt katmanıyla birlikte B6'da taşınır.

### AV-2 — B5 ayar anahtarları

**Ne:** `ui\settings.py` (88 satır) içindeki `Setting` ve `PrintSetting` enum'ları ve
tipli erişim. Python stored-name üretimini birebir koru:
`HIDDEN_KINDS` → `hiddenKinds`, `AUTO_CENTER` → `print/auto_center`. Eski **küçük harfli**
değerler de okunabilmeli (Python'daki not: `print/scaling` yok sayılır, varsayılan
Actual Size).

**Nereye:** `crates/pdftouch-settings/`. Bu adımda **yalnızca** anahtar adları, tipler ve
değerin addan üretilmesi + testleri. Depolama (kayıt defteri / `%LOCALAPPDATA%`) ve
`QSettings` devralma **bu işin dışında**, B5'te ana oturumda.

**Bitti sayılma ölçütü:** her enum üyesi için saklanan ad testle sabitlendi (Python'daki
adla aynı), `clippy` temiz.

### AV-3 — Sayfa aralığı ve kâğıt boyu

**Ne:** `ui\document.py` içindeki **saf** parçalar — `parse_page_range` (`'1-3, 5, 8-'` →
sıfır tabanlı sıralı indeksler, hatalı girdide hata mesajı Python'daki metinle **aynı**),
`PageSize` (A3/A4/A5/B5/Letter/Legal + `label` kuralı), `Anchor`, `InfoField`
(`pdf_key` = `/Title`...).

**Nereye:** `crates/pdftouch-core/src/pagerange.rs` (yeni dosya) + `lib.rs`'e tek satır
`pub mod pagerange;`. Core'un bağımlılığı **sıfır kalmalı**. `document.py`'nin geri kalanı
(`Document`, anlık görüntüler, sayfa işlemleri) **ana oturumun işi** — oraya girmeyin.

**Bitti sayılma ölçütü:** geçerli/geçersiz aralıklar testli (boş girdi, `8-`, `-3`,
`;` ayıracı, ters aralık, sayfa sayısını aşan aralık), hata metinleri Python'la aynı.

### AV-4 — Doğrulama turu ve `tools/README.md`

Sekiz karşılaştırma betiğini sırayla çalıştır (komutlar `docs/SONRAKI_OTURUM.md`'nin
sonunda), çıktıları **özetle** (vaka/satır sayısı + sonuç satırı) ve `tools/README.md`'yi
güncel tut. Betikleri **değiştirme**; bir betik kırıldıysa sebebini yaz, düzeltmeyi ana
oturuma bırak. Kişisel veri kuralı: Python tarafındaki `tests/data/` içeriği çıktıya basılmaz.

### AV-5 — İkon iskeleti

`assets/icons/` dizini, `assets/icons/LICENSE.txt` (FatCow Farm-Fresh, CC-BY 3.0 atıf
metni) ve Help > About'ta gösterilecek atıf dizesinin nerede duracağına dair kısa not.
**İkon dosyası indirilmez** (dışarı erişim yasak) — ikonların kendisi kullanıcı onayıyla
gelir. Foxit'in ikonları **kopyalanmaz**.

### AV-6 — Python testlerinin taşınabilirlik envanteri

`src\tests\` altındaki 11 test dosyasını tek tek gez; her biri için: satır sayısı,
Rust'ta karşılığı **var mı** (hangi test dosyaları), yoksa hangi aşamaya
bağlı (B0/B2/B6...). Çıktı: `docs/TEST_ENVANTERI.md`, tek tablo. Kod yazılmaz.
`test_ui.py`'nin Rust'ta karşılığı olmayacağı şartnamede yazılı — bunu tabloda belirt.
