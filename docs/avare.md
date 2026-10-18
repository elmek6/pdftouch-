# Avare işler — paralel agent'lara verilebilecek, birbirinden bağımsız küçük işler

Bu dosya **ana oturumun yolunu kesmeyen** işleri tutar. Her iş tek başına anlaşılır,
tek başına doğrulanır ve tek bir commit'le kapanır. Aşama işleri (B0/4 PDFium, B1–B8
arayüz) buraya **girmez**, onlar ana oturumda yapılır; sıradaki aşama için
`docs/YAPILACAKLAR.md`'ye bakın.

---

## Kurallar (bir işe başlamadan önce oku, hepsi zorunlu)

1. **Önce şu üçünü oku:** `.claude/CLAUDE.md` (kurallar ve 7 değişmez) →
   `docs/DURUM.md` (nerede kaldığımız) → `docs/YAPILACAKLAR.md` (açık kalemler).
   Doğrulama betikleri için `tools/README.md`.
2. **Türkçe konuş, commit mesajı Türkçe.** Arayüz metinleri basit İngilizce.
3. **İşi üstlendiğini yaz.** Aşağıdaki listede işin satırındaki `Durum: boş` ifadesini
   `Durum: alındı (<kısa ad>)` yap ve **önce bunu commit et**. İş bitince
   `Durum: bitti (<commit>)` yap. İki agent aynı işe girmesin.
4. **Yalnızca işin "Dokunulacak dosyalar" listesindeki dosyalara dokun.** Başka bir
   dosyayı değiştirmen gerekiyorsa işi bırak ve nedenini yaz. `Cargo.toml`'da yalnızca
   `members` satırına dokunulabilir.
5. **Proje klasörünün dışına çıkma.** Tek izinli istisna: Python sürümünü **okumak**
   (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`). Oraya **yazmak yasak**. Başka klasörde
   arama, internetten font/PDF/ikon/DLL indirme **yasak**. Örnek dosya gerekiyorsa
   **kodla üret**.
6. **Kişisel veri:** Python tarafındaki `tests/data/DHL01.pdf` ve `ss/` içeriği
   ekrana/çıktıya **basılmaz**, bu depoya **kopyalanmaz**. Metin gerekiyorsa hash
   karşılaştır (7. değişmez).
7. **Tip güvenliği (6. değişmez):** string anahtar yok. Sabit küme → `enum`, çok değer
   → `struct`. String yalnızca dış biçimlerde (PDF operatörleri/anahtarları, glif adları,
   TTF tablo etiketleri, kayıt defteri/dosya anahtar adları).
8. **Bitirmeden önce üçü de temiz olmalı** (`Derle.bat`'ın yaptığı):
   ```
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
   `cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
   Uzun komutlara `timeout 90` ekle.
9. **Yerel commit, push yok, uzak depo yok.** Dal açma; `main` üzerinde çalış.
   Commit mesajı kalıbı:
   ```
   AV-<n>: <tek satır özet>

   <ne yapıldı, neden; doğrulama satırı>

   Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>
   ```
10. **Testsiz iş bitmiş sayılmaz.** Yeni davranışın testi olacak; yeni karşılaştırma
    betiği `FARK YOK` (ya da bilinen sapma + `GERCEK FARK YOK`) basacak.
11. **Belgeyi güncelle:** iş bir sapma yarattıysa `docs/DURUM.md`'deki "Bilinen
    sapmalar" listesine, yeni bir betik yazdıysan `tools/README.md`'ye bir madde ekle.
12. Takıldığın yerde **uydurmadan** sor: işi `Durum: boş`a geri çevir, ne denediğini ve
    nerede tıkandığını bu dosyaya iki satırla yaz.

### Yapma

- `Derle.bat`, `Cargo.lock`, `.gitignore`, `.claude/` dosyalarını değiştirmek.
- Köke yeni dosya koymak. Geçici dosyalar **scratchpad**'e (`%TEMP%` altındaki oturum
  klasörü), depoya girmez.
- Python projesine dokunmak, yeni bağımlılık (crate) eklemek — ikisi de kullanıcı kararı.
- Birden fazla işi tek commit'te karıştırmak.

---

## İşler

Her işin başındaki zorluk: **kolay** (mekanik), **orta** (biraz tasarım kararı var).

### AV-7 — `parse_page_range` unicode rakamları kabul etsin · kolay

**Durum: alındı (Copilot)**

Python'un `int()`'i `'١٢'` gibi unicode rakamları kabul eder, bizim ayrıştırıcımız
etmiyor; `docs/YAPILACAKLAR.md`'de "düzeltilmesi B2'ye bırakıldı" diye duruyor. Artık
düzeltilebilir.

- Nerede: `crates/pdftouch-core/src/pagerange.rs`, `digits`/sayı okuyan yardımcı.
- Kural: Python `int()` ne kabul ediyorsa o — `str::chars` üzerinde
  `char::to_digit(10)` her unicode ondalık rakamı çözer. Boşluk kırpma, `+`/`-`,
  alt çizgi davranışı **değişmeyecek** (şu an Python'u taklit ediyor).
- Test: `'١٢-٣٤'`, karışık (`'1-٣'`), rakam olmayan unicode (`'½'`) reddedilir.
- Bitince `docs/YAPILACAKLAR.md`'deki "Sapma (küçük)" maddesini sil.

**Dokunulacak dosyalar:** `crates/pdftouch-core/src/pagerange.rs`,
`crates/pdftouch-core/tests/` (yeni test dosyası ya da var olana ek),
`docs/YAPILACAKLAR.md`.

---

### AV-8 — `tools/karsilastir_sayfa_araligi.py` · kolay

**Durum: boş**

`pagerange.rs`'in Python karşılığı (`ui/document.py` içindeki `parse_page_range`,
`PageSize`, `Anchor`, `InfoField`) hiç betikle karşılaştırılmadı; AV-3'te elle
bakılmıştı. Betik yaz.

- Vakalar **kodla üretilecek**: geçerli aralıklar (`'1-3, 5, 8-'`, `' 2 '`, `'3;5'`),
  sınır vakaları (`''`, `'0'`, `'5-2'`, `'1-999'`, `'abc'`, `'-'`, `'1,,2'`), sayfa
  sayısı 1/3/50 ile çarpım. AV-7 bittiyse unicode rakam vakaları da.
- Karşılaştırılan: başarılıysa sayfa listesi, başarısızsa yalnızca **başarısızlık**
  (iki taraf gerekçeyi farklı adlandırıyor). Ayrıca altı `PageSize`'ın ölçüleri (ham
  bit), etiketleri, `Anchor` ve `InfoField`'in adları/PDF anahtarları.
- Rust tarafı için `crates/pdftouch-core/examples/dump_sayfa_araligi.rs` yaz; var olan
  dökümcülerin (`examples/dump_truetype.rs`) biçimini izle: float ham bit, metin hex.
- `tools/README.md`'ye bir paragraf + çalıştırma satırı + beklenen çıktı ekle.

**Dokunulacak dosyalar:** `tools/karsilastir_sayfa_araligi.py`,
`crates/pdftouch-core/examples/dump_sayfa_araligi.rs`, `tools/README.md`.

---

### AV-9 — `tools/karsilastir_yazdirma.py` · orta

**Durum: boş**

`crates/pdftouch-print` (AV-1'de geldi) yazdırma yerleşiminin aritmetiğini tutuyor ve
Python'la **elle** karşılaştırıldı. Betikle karşılaştır.

- Python karşılığı: `src/pdfedit/ui/printing.py` içindeki sayfa seçimi ve yerleşim
  hesabı (Qt çağrıları yok, yalnızca aritmetik olan kısımlar).
- Karşılaştırılan: `select_pages` (aralık kipi, alt küme, geçerli sayfa), `grid`,
  `place`, `layout`, `with_copies`, `render_scale`, `fmt_mm`. Vakalar: sayfa sayısı ×
  kip × ölçek × n-up × kenar boşluğu çarpımı, kodla üretilir. Float'lar **ham bit**.
- Rust tarafı: `crates/pdftouch-print/examples/dump_yazdirma.rs`.
- Python tarafında Qt'ye bağlı bir şeye çağrı gerekiyorsa **o vakayı derleme koyma** ve
  nedenini betiğin başındaki "sözleşmeler" bölümüne yaz.

**Dokunulacak dosyalar:** `tools/karsilastir_yazdirma.py`,
`crates/pdftouch-print/examples/dump_yazdirma.rs`, `tools/README.md`.

---

### AV-10 — `tools/karsilastir_ayarlar.py` · kolay

**Durum: boş**

`crates/pdftouch-settings` yalnızca anahtar adlarını ve tiplerini tutuyor (AV-2).
Adların Python'daki saklanan adlarla birebir aynı olduğunu betikle kanıtla.

- Python karşılığı: `src/pdfedit/ui/settings.py` (ve anahtarların kullanıldığı yerler).
- Karşılaştırılan: her `Setting`/`PrintSetting` için saklanan ad, harf büyüklüğünden
  bağımsız çözümleme (`from_stored_name`), varsayılan değerler varsa onlar.
- Python'da anahtar adları kod içine gömülü dizgelerse betiğin başına bunu yaz ve
  **adları Python kaynağından okuyarak** (kaynakta arayarak, elle yazmadan) karşılaştır;
  elle kopyalanmış liste karşılaştırma sayılmaz.
- Rust tarafı: `crates/pdftouch-settings/examples/dump_ayarlar.rs`.

**Dokunulacak dosyalar:** `tools/karsilastir_ayarlar.py`,
`crates/pdftouch-settings/examples/dump_ayarlar.rs`, `tools/README.md`.

---

### AV-11 — doğrulama turu ve `tools/README.md` tablosu · kolay

**Durum: boş**

`tools/README.md`'nin sonundaki "Son doğrulama turu" tablosu B0/3'te eklenen
betiklerle güncellendi ama **bir kerede baştan sona çalıştırılmadı**. Hepsini çalıştır,
tabloyu gerçek sayılarla yenile.

- Çalıştır (sırayla, her birine `timeout 600`):
  ```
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
  ```
- Her biri `exit=0` vermeli. Vermeyen olursa **düzeltmeye kalkma**: çıktıyı bu dosyanın
  altındaki "Takıldı" bölümüne yaz ve işi bırak.
- Tabloya her betiğin bastığı vaka/satır sayısını ve sonucunu yaz, tarihi güncelle.
- `docs/DURUM.md`'de yazan test sayısının (`373`) `cargo test` toplamıyla aynı olduğunu
  da doğrula; farklıysa düzelt.

**Dokunulacak dosyalar:** `tools/README.md`, `docs/DURUM.md` (yalnızca sayı/tarih),
`docs/avare.md` (durum satırı).

---

### AV-12 — ayarların depolanması (B5'in yarısı) · orta

**Durum: boş**

`pdftouch-settings` adları tutuyor, **depolama yok**. Python `QSettings` kullanıyor
(Windows'ta kayıt defteri). Kararı kullanıcı verdi: Rust sürümü **`%LOCALAPPDATA%`
altında bir dosyada** tutar, ama Python'un kayıt defterindeki ayarlarını **okuyup
devralır** (bir kez, dosya yoksa).

- Yaz: `crates/pdftouch-settings/src/store.rs` — tipli oku/yaz (`Setting`,
  `PrintSetting`), değer türleri `enum` ile (bool/i64/f64/String/liste), dosya biçimi
  **elle yazılmış basit satır biçimi** (yeni bağımlılık **yok**: `serde`/`toml`/`json`
  crate'i eklemek yasak, kullanıcı kararı).
- Yol: `%LOCALAPPDATA%\PDFTouch\settings.txt`. Kaydetme **geçici dosyadan** geçsin
  (yarım dosya kalmasın), `pdftouch-pdf/src/file.rs`'teki `save_path` deseni gibi.
- Devralma: kayıt defterini **okumak** için bu aşamada `windows` crate'i yok; o yüzden
  devralmayı `fn inherit_from(lines: &[(&str, &str)])` gibi **saf** bir fonksiyon
  olarak yaz ve testle. Kayıt defterinden gerçekten okuma B5'te `windows` crate'iyle
  gelecek — bu işte **yapılmayacak**, yalnızca saf kısmı.
- Test: yazılan dosya okunduğunda aynı değerler; bozuk satır atlanır; bilinmeyen anahtar
  korunur (ileride eklenen bir anahtar silinmesin); harf büyüklüğü duyarsız çözümleme.

**Dokunulacak dosyalar:** `crates/pdftouch-settings/src/` (yeni `store.rs` + `lib.rs`'e
`pub mod store;`), `crates/pdftouch-settings/tests/`, `docs/YAPILACAKLAR.md` (B5 satırı).

---

### AV-13 — `docs/` ve kod arasındaki sayı tutarlılığı · kolay

**Durum: boş**

Belgelerde geçen sayılar (test sayısı, satır sayısı, crate listesi, dosya düzeni ağacı)
kodla uyumlu mu? Uyumsuz olanları düzelt — **yalnızca sayıları ve dosya adlarını**,
anlatıyı değiştirme.

- Denetle: `docs/DURUM.md`'deki "Dosya düzeni" ağacı gerçek `crates/*/src/*` ile aynı mı;
  test sayısı `cargo test` toplamıyla aynı mı; `docs/YAPILACAKLAR.md`'deki aşama
  tablosu `docs/DURUM.md`'deki "Biten aşamalar" ile çelişiyor mu.
- Bulduğun her uyumsuzluğu commit mesajında tek tek yaz.

**Dokunulacak dosyalar:** `docs/DURUM.md`, `docs/YAPILACAKLAR.md`.

---

## Takıldı

(Bir iş yarıda kaldıysa buraya iki satır: hangi iş, nerede tıkandı.)
