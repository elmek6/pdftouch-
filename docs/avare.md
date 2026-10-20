# Avare işler — paralel agent'lara verilebilecek, birbirinden bağımsız küçük işler

Bu dosya **ana oturumun yolunu kesmeyen** işleri tutar. Her iş tek başına anlaşılır,
tek başına doğrulanır ve tek bir commit'le kapanır. Arayüzün kendisi (B1–B8: `egui`
kabuğu, sayfa görünümü, paneller, diyaloglar) buraya **girmez**, o ana oturumda yapılır;
nerede kaldığımız ve sıradaki adımlar için `docs/DURUM.md`'ye bakın.

Durum (2026-10-20): **B2 bitti** — çekirdek, nesne modeli, font gömme, belge katmanı,
PDFium render, arayüz kabuğu ve sayfa görünümü (`crates/pdftouch-app`) hazır, çalışan bir
`.exe` var. Ana oturum **B3 panellerinde**. B2'nin saf aritmetiğini (AV-16) ana oturum
`crates/pdftouch-app/src/view.rs`'e kendisi yazdı; geriye AV-16'nın **Python karşılaştırma
betiği** ve AV-17 (şerit/küçük resim aritmetiği — B3 küçük resimleri ve ileride sürekli
kaydırma için) kaldı. Ana oturumla **aynı dosyaya dokunmazlar**.

---

## Kurallar (bir işe başlamadan önce oku, hepsi zorunlu)

1. **Önce şunları oku:** `AGENTS.md` (kurallar, öncelik sırası, katmanlar, 7 değişmez) →
   `docs/DURUM.md` (nerede kaldığımız, açık kalemler, bilinen sapmalar).
   Kalan aşamaların şartnamesi `docs/RUST_GECIS.md`, doğrulama betikleri
   `tools/README.md`.
2. **Türkçe konuş, commit mesajı Türkçe.** Arayüz metinleri basit İngilizce.
3. **İşi üstlendiğini yaz.** Aşağıdaki listede işin satırındaki `Durum: boş` ifadesini
   `Durum: alındı (<kısa ad>)` yap ve **önce bunu commit et**. İş bitince
   `Durum: bitti (<commit>)` yap. İki agent aynı işe girmesin.
4. **Yalnızca işin "Dokunulacak dosyalar" listesindeki dosyalara dokun.** Başka bir
   dosyayı değiştirmen gerekiyorsa işi bırak ve nedenini yaz. Kök `Cargo.toml`'da
   yalnızca `members` satırına dokunulabilir. **Yeni crate açarsan** katmanını
   `AGENTS.md` tablosuna **ve** `crates/pdftouch-app/tests/layers.rs`'e de yaz
   (ikisi izinli); yazmazsan `every_crate_is_in_the_table` testi kırılır.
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
   Uzun komutlara `timeout 90` ekle. Release derlemesi ~1,5 dk sürer.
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
    nerede tıkandığını bu dosyanın sonundaki "Takıldı" bölümüne iki satırla yaz.

### Yapma

- `Derle.bat`, `Cargo.lock`, `.gitignore`, `.claude/` dosyalarını değiştirmek.
- Köke yeni dosya koymak. Geçici dosyalar **scratchpad**'e (`%TEMP%` altındaki oturum
  klasörü), depoya girmez.
- Python projesine dokunmak, yeni bağımlılık (crate) eklemek — ikisi de kullanıcı kararı.
  (Bugüne kadar alınanlar: `lopdf 0.45`, `pdfium-render 0.9.4`. Başkası eklenmez.)
- `vendor/pdfium.dll`'i depoya eklemek ya da yerini değiştirmek. PDFium'a dokunan testler
  DLL yokken **atlanıp geçmeli**, derlemeyi kırmamalı (`pdftouch-pdfium/tests/viewer.rs`
  bunun örneği).
- `crates/pdftouch-app`'e (arayüz, B1'de geldi) dokunmak ya da yeni bir yere
  `egui`/`eframe` eklemek — arayüz ana oturumda. AV-16/AV-17'nin açtığı
  `crates/pdftouch-view` **saf** kalır, `egui` görmez.
- Birden fazla işi tek commit'te karıştırmak.

---

## İşler

Her işin başındaki zorluk: **kolay** (mekanik), **orta** (biraz tasarım kararı var),
**zor** (saf da olsa hacimli; karşılaştırma gerekir).

### AV-7 — `parse_page_range` unicode rakamları kabul etsin · kolay

**Durum: bitti (95faa1a)**

Tabloyu tüm kod noktalarında Python'un `unicodedata`'sıyla karşılaştırdık, fark yok.
Bu işin açtığı tek uç: `str.strip()` ile `str::trim`'in boşluk kümesi farkı
(`docs/DURUM.md`, 13. sapma) — bilinçli olarak düzeltilmedi.

---

### AV-8 — `tools/karsilastir_sayfa_araligi.py` · kolay

**Durum: bitti (fecae88)**

`pagerange.rs`'in Python karşılığı (`ui/document.py` içindeki `parse_page_range`,
`PageSize`, `Anchor`, `InfoField`) hiç betikle karşılaştırılmadı; AV-3'te elle
bakılmıştı. Betik yaz.

- Vakalar **kodla üretilecek**: geçerli aralıklar (`'1-3, 5, 8-'`, `' 2 '`, `'3;5'`),
  sınır vakaları (`''`, `'0'`, `'5-2'`, `'1-999'`, `'abc'`, `'-'`, `'1,,2'`), sayfa
  sayısı 1/3/50 ile çarpım, **unicode rakamlar** (AV-7 bitti: `'١٢-٣٤'`, `'1-٣'`, `'½'`).
- Karşılaştırılan: başarılıysa sayfa listesi, başarısızsa yalnızca **başarısızlık**
  (iki taraf gerekçeyi farklı adlandırıyor). Ayrıca altı `PageSize`'ın ölçüleri (ham
  bit), etiketleri, `Anchor` ve `InfoField`'in adları/PDF anahtarları.
- U+001C–U+001F ile başlayan dizgeler **bilinen sapmadır** (13. sapma): derleme koy ve
  `BILINEN` kümesinde ayrı say, `GERCEK FARK YOK` ile bitir.
- Rust tarafı için `crates/pdftouch-core/examples/dump_sayfa_araligi.rs` yaz; var olan
  dökümcülerin (`examples/dump_truetype.rs`) biçimini izle: float ham bit, metin hex.
- `tools/README.md`'ye bir paragraf + çalıştırma satırı + beklenen çıktı ekle.

**Dokunulacak dosyalar:** `tools/karsilastir_sayfa_araligi.py`,
`crates/pdftouch-core/examples/dump_sayfa_araligi.rs`, `tools/README.md`, `docs/avare.md`.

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
`crates/pdftouch-print/examples/dump_yazdirma.rs`, `tools/README.md`, `docs/avare.md`.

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
`crates/pdftouch-settings/examples/dump_ayarlar.rs`, `tools/README.md`, `docs/avare.md`.

---

### AV-11 — doğrulama turu ve `tools/README.md` tablosu · kolay

**Durum: boş**

`tools/README.md`'nin sonundaki "Son doğrulama turu" tablosunda on bir betik var ama
**bir kerede baştan sona çalıştırılmadı** (B0/4'te eklenen `karsilastir_render.py` dahil).
Hepsini çalıştır, tabloyu gerçek sayılarla yenile.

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
  python tools\karsilastir_render.py      %TEMP%\pdftouch-dogrulama
  ```
- Her biri `exit=0` vermeli. Vermeyen olursa **düzeltmeye kalkma**: çıktıyı "Takıldı"
  bölümüne yaz ve işi bırak.
- Tabloya her betiğin bastığı vaka/satır sayısını ve sonucunu yaz, tarihi güncelle.
- `docs/DURUM.md`'de yazan test sayısının (`411`) `cargo test` toplamıyla aynı olduğunu
  da doğrula; farklıysa düzelt.

**Dokunulacak dosyalar:** `tools/README.md`, `docs/DURUM.md` (yalnızca sayı/tarih),
`docs/avare.md`.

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
`pub mod store;`), `crates/pdftouch-settings/tests/`, `docs/DURUM.md` (B5 satırı),
`docs/avare.md`.

---

### AV-13 — `docs/` ve kod arasındaki sayı tutarlılığı · kolay

**Durum: boş**

Belgelerde geçen sayılar (test sayısı, satır sayısı, crate listesi, dosya düzeni ağacı)
kodla uyumlu mu? Uyumsuz olanları düzelt — **yalnızca sayıları ve dosya adlarını**,
anlatıyı değiştirme.

- Denetle: `docs/DURUM.md`'deki "Dosya düzeni" ağacı gerçek `crates/*/src/*` ile aynı mı;
  test sayısı `cargo test` toplamıyla aynı mı; "Aşama durumu" tablosu ile "Açık kalemler"
  listesi birbiriyle çelişiyor mu; `RUST_GECIS.md`'de biten bir aşamanın şartnamesi
  kalmış mı.
- Bulduğun her uyumsuzluğu commit mesajında tek tek yaz.

**Dokunulacak dosyalar:** `docs/DURUM.md`, `docs/RUST_GECIS.md`, `docs/avare.md`.

---

### AV-14 — `tools/karsilastir_tek_sayfa.py` · orta

**Durum: boş**

B0/4a'da gelen `PdfFile::single_page` (Python'un `Document._single_page`'i) yalnızca
Rust testleriyle korunuyor; iki tarafın **aynı sayfa sözlüğünü** kurduğu betikle
gösterilmedi. `karsilastir_render.py` bunu dolaylı ölçüyor (kaplamadan gelen geometri),
ama sözlük ağacının kendisi karşılaştırılmadı.

- Karşılaştırılan: tek sayfalık kopyanın **sözlük ağacı** — miras alınan `/MediaBox`,
  `/CropBox`, `/Rotate`, `/Resources`; sayfanın `/Contents` (bayt birebir), `/Group`,
  `/UserUnit`; `/Annots` (dosyaya işaret eden `/P`, `/Dest`, `/A`, `/AA`, `/Popup`,
  `/IRT`, `/Parent`, `/StructParent`, `/PA` **atılmış** olarak); katalogdaki
  `/OCProperties`. Ayrıca "kopyalanamaz" kararı: `/AcroForm` + `/Widget` açıklaması olan
  sayfa iki tarafta da **None/`None`** vermeli.
- Vakalar kodla üretilir: miras kutu, kendi kutusu, dönmüş sayfa, `/Group` ve
  `/UserUnit`, iki açıklama (biri link anahtarlı), `/OCProperties`, form alanı,
  form alanı **olmayan** `/Widget`, `/AcroForm` ama widget yok, bozuk `/Annots`
  (sayı), çok akışlı sayfa, şifreli dosya.
- Nesne numaraları ve dosya baytları karşılaştırılmaz (8. sapma): ağaç **yapı olarak**
  basılır (anahtar adları + çözülmüş değerler), gerçel sayılar ham bit.
- Rust tarafı: `crates/pdftouch-pdf/examples/dump_tek_sayfa.rs` — `single_page`'in
  ürettiği baytları `lopdf` ile yeniden açıp ağacı basar; `examples/dump_gomme.rs`'in
  biçimini izle.

**Dokunulacak dosyalar:** `tools/karsilastir_tek_sayfa.py`,
`crates/pdftouch-pdf/examples/dump_tek_sayfa.rs`, `tools/README.md`, `docs/avare.md`.

---

### AV-15 — `tools/karsilastir_bitmap.py` · orta

**Durum: boş**

`karsilastir_render.py`'nin sözleşmesinde "**bitmap karşılaştırılmaz**" yazıyor: iki
taraf aynı PDFium'u çağırıyor ama ölçek ve biçim arayüzün kararıydı. B0/4 bittiğine göre
bu artık ölçülebilir — aynı ölçekte, aynı biçimde (BGR) iki tarafın ürettiği pikseller
**bayt birebir** aynı olmalı.

- Python karşılığı: `Document.render(page, scale, annotations)` (pypdfium2
  `page.render(scale=..., may_draw_forms=..., draw_annots=...)`).
- Rust tarafı: `crates/pdftouch-pdfium/examples/dump_bitmap.rs` —
  `PdfiumViewer::render`'ın verdiği `Bitmap`'in **hash'i** ve ölçüleri basılır
  (pikseller ekrana basılmaz; 7. değişmez değil ama çıktı okunabilir kalsın).
  Hash: elle yazılmış bir FNV-1a ya da toplam — **yeni bağımlılık yok**.
- Vakalar: `karsilastir_render.py`'nin ürettiği vaka dosyalarının aynısı (betikten
  içe aktarmak yerine kendi üreticisini yaz, iki betik birbirine bağlı olmasın) ×
  ölçek {0,5, 1,0, 2,0} × açıklamalı/açıklamasız. Kaplama yolu da ölçülsün: düzenleme
  sonrası aynı sayfa.
- **Beklenen sapma olabilir**: iki taraf arabellek adımını (stride) farklı
  doldurabilir ya da PDFium sürümü aynı olduğu için hiç fark olmayabilir. Fark çıkarsa
  **nedenini bul ve yaz**; satır dolgusu (padding) farkıysa karşılaştırmayı satır satır
  (her satırın yalnızca `width*3` baytı) yap ve bunu sözleşme olarak betiğe yaz.
  Pikseller gerçekten farklıysa **düzeltmeye kalkma**: `docs/DURUM.md`'ye sapma
  maddesi ekle ve işi öyle kapat.

**Dokunulacak dosyalar:** `tools/karsilastir_bitmap.py`,
`crates/pdftouch-pdfium/examples/dump_bitmap.rs`, `tools/README.md`, `docs/DURUM.md`
(sapma çıkarsa), `docs/avare.md`.

---

### AV-16 — sayfa görünümünün saf geometrisi (B2'nin hazırlığı) · zor

**Durum: yarısı yapıldı — kalan: karşılaştırma betiği.** Aritmetik ana oturumca B2'de
yazıldı: `crates/pdftouch-app/src/view.rs` (`pdftouch-view` crate'i **açılmadı**, modül
uygulama crate'inde) ve `crates/pdftouch-app/tests/view.rs`'te elle çıkarılmış 17 testi var.
Alınacak iş: aşağıdaki **Python karşılaştırma betiği** — `tools/karsilastir_gorunum.py` +
`crates/pdftouch-app/examples/dump_gorunum.rs`, `view.rs`'in `object_rect`, `hits`,
`band_hits`, `handle_at`, `resize_scale`, `resized_rect`, `resize_matrix`, `drag_offset`
fonksiyonlarını Python `PageView` ile aynı girdilerde **ham bit** karşılaştırır. Yeni crate
açma; `view.rs` olduğu gibi kalır (bir fark çıkarsa durup ana oturuma yaz). Aşağıdaki tarif
özgün hâliyle duruyor, "yeni crate" ve "`pdftouch-core`'a bağımlılık" kısımlarını yok say.

B2 (sayfa görünümü) en büyük tek kalem ve şartname şunu söylüyor: *hit-test ve tutamaç
geometrisi **saf fonksiyon** olarak yazılıp çizimden ayrı test edilmeli*. Bu iş o saf
yarıyı `egui`'ye hiç dokunmadan getirir; ana oturum B2'de yalnızca çizimi ve fareyi
bağlar. **Arayüz crate'i açma, `egui`/`eframe` ekleme.**

- Yeni crate: `crates/pdftouch-view/` (bağımlılık yalnızca `pdftouch-core`).
- Python karşılığı: `src/pdfedit/ui/page_view.py`'nin Qt'siz aritmetiği —
  `object_rect`, `hits` (tolerans `2.0 / zoom`, **küçük nesne önce**, eşitlikte üstteki
  kazanır, gizli türler atlanır), `band_hits`, `_handle_points` / `handle_at`
  (`HANDLE = 3`, `HANDLE_HIT = 5`, yassı kutuda kenar tutamaçları atlanır),
  `_resize_scale` (`MIN_SIZE = 2`, Shift ile oran korunur, çapa karşı köşe/kenar),
  `_resized_rect`, `resize_matrix` (aygıt uzayındaki ölçeği sayfa uzayına çeviren
  `dev @ scale @ dev⁻¹`), `_drag_offset` (Shift ile tek eksene kilitlenme),
  `from_page`/`to_page`. `Tool` enum'u (etiketleri ve ipuçları) de buraya gelir.
- **Qt tipleri taşınmaz:** `QPointF`/`QRectF` yerine `struct Point`/`struct Rect`
  (ya da çekirdekte varsa onlar), değiştirici tuşlar için `struct Modifiers`
  (6. değişmez: bool yığını değil, adlandırılmış alanlar). Çizim, imleç ve olay işleme
  **bu işte yok** (`_handle_cursor` taşınabilir, imleç türü `enum` olur).
- Test: her fonksiyon için `#[test]`; özellikle sıralama kuralı (küçük önce, eşitlikte
  üstteki), yassı kutu tutamakları, Shift kısıtları, dönmüş sayfada `resize_matrix`.
- Karşılaştırma betiği **zorunlu**: `tools/karsilastir_gorunum.py` +
  `crates/pdftouch-view/examples/dump_gorunum.rs`. Python tarafında `PageView`'ı
  **kurmadan** (Qt penceresi açmadan) bu fonksiyonları çağırmak gerekir; sınıf
  örneklemesi gerekiyorsa `QApplication` açma — fonksiyonları `staticmethod`/saf
  oldukları ölçüde doğrudan çağır, olmuyorsa aritmetiği Python tarafında **kaynaktan
  okuyarak değil, çağırarak** ölçmenin bir yolunu bul ve yöntemi betiğin başına yaz.
  Hiçbir yolu yoksa işi bırak ve "Takıldı"ya yaz — elle kopyalanmış beklenen değer
  karşılaştırma sayılmaz.
- Vakalar kodla üretilir: nesne sınırları listesi × zoom {0,5, 1, 2,5} × tıklama
  noktaları ızgarası × gizli tür kümeleri × tutamaç sürükleme vektörleri, dönmüş ve
  kırpılmış sayfanın aygıt matrisi dahil. Float'lar **ham bit**.

**Dokunulacak dosyalar:** `crates/pdftouch-view/**` (yeni), kök `Cargo.toml`
(`members` satırı), `tools/karsilastir_gorunum.py`, `tools/README.md`, `docs/avare.md`.

---

### AV-17 — şerit ve küçük resim yerleşiminin aritmetiği · orta

**Durum: boş**

B2/B3'ün ikinci saf parçası: sürekli kaydırmada hangi sayfa görünür, hangisi bitmap'ini
bırakır, küçük resim hangi ölçekte çizilir. Hepsi sayı işi; Qt'siz yazılabilir ve
AV-16'dan bağımsızdır (ayrı dosya, ayrı modül).

- Python karşılığı: `page_view.py` içindeki `PageStrip` — `position` (görünümün
  tepesindeki `(sayfa, oran)`, zoom sonrası yeri korumak için), `visible_pages`
  (görünür yükseklikleriyle), `most_visible` (eşitlikte küçük indeks), `release_far`
  (`KEEP = 1.5` görünüm yüksekliği), `scroll_to`; bir de `thumbnails.py`'nin `_fit`'i
  (`SIZE = 96`, en uzun kenara göre ölçek, `max(1, round(...))`).
- Yaz: saf fonksiyonlar, girdi **sayfa yükseklikleri + boşluk + görünüm yüksekliği +
  kaydırma konumu**, çıktı `struct`/`enum` (6. değişmez). Modül adı `strip`;
  AV-16 yapıldıysa `crates/pdftouch-view/src/strip.rs`, yapılmadıysa aynı crate'i
  sen aç (o zaman AV-16'nın crate kurma adımını sen yapmış olursun, bunu commit
  mesajına yaz).
- Test: tek sayfa, çok sayfa, sürekli/tek sayfa kipi, görünümden büyük sayfa, sıfır
  yükseklik, zoom değişince konumun korunması (`position` → `scroll_to` turu).
- Karşılaştırma betiği: `tools/karsilastir_serit.py` + `examples/dump_serit.rs`.
  AV-16'daki Qt uyarısı burada da geçerli: `PageStrip`'i kurmadan çağıramıyorsan
  "Takıldı"ya yaz, elle beklenen değer yazma.

**Dokunulacak dosyalar:** `crates/pdftouch-view/src/strip.rs` (+ gerekiyorsa crate'in
kendisi ve kök `Cargo.toml`'un `members` satırı), `crates/pdftouch-view/tests/`,
`tools/karsilastir_serit.py`, `tools/README.md`, `docs/avare.md`.

---

### AV-18 — üretim kodundaki `expect()` borcu (çökmeme kuralı) · küçük

**Durum: bitti (86dd7a6)**

`AGENTS.md`'nin 2. önceliği "asla çökme". Bu işte kapsanan sekiz `expect()` kaldırıldı:

- `crates/pdftouch-core/src/clipboard.rs` (3)
- `crates/pdftouch-core/src/editor.rs` (2)
- `crates/pdftouch-core/src/truetype.rs` (1)
- `crates/pdftouch-doc/src/lib.rs` (1)
- `crates/pdftouch-pdfium/src/lib.rs` (1)

`pdftouch-app` kapsam dışı ve ana oturumun B3 dosyalarına dokunulmadı; kalan on çağrı
`shell.rs` (9) ve `pageview.rs` (1) içinde. `matrix.rs:201` test içindedir. Çalışma alanı
lint'ine `unwrap_used`/`expect_used` eklenmedi.

- Her biri bir ön koşula dayanıyor ("editör az önce eklendi", "kesin boş numara var").
  Ön koşulu **kanıtlayan** yapıya geç (`let Some(x) = ... else { return ... }`,
  `?`, ya da değeri tipte taşıyıp `Option`'ı hiç oluşturmama). Mümkünse `Result`
  tipini genelleme; kamuya açık imza değişecekse **dur** ve "Takıldı"ya yaz.
- Davranış **bire bir aynı** kalmalı: karşılaştırma betikleri (`tools/`) ve testler
  `FARK YOK` demeli. Hata yoluna ulaşılamıyorsa bile o yol için bir birim test yaz.
- Bitince çalışma alanı `Cargo.toml` lint'ine `unwrap_used = "warn"` ve
  `expect_used = "warn"` **ekleme** — `pdftouch-app` hâlâ ihlal ediyor ve `Derle.bat`
  `-D warnings` ile kırılır.

**Dokunulacak dosyalar:** yukarıdaki beş `src` dosyası, ilgili `tests/`, `docs/avare.md`.

---

## Ana oturumun elindekiler (buraya girmeyin)

- **B2** — sayfa görünümü: PDFium bitmap'i `egui` dokusu, zoom/kaydırma, seçim,
  sürükleme, tutamaçlar. (**B1** — `egui` kabuğu — bitti: `crates/pdftouch-app`.)
- **B0/2b** — görüntü çözme; çözücü kararı kullanıcıya sorulacak, karar verilmeden
  kimse başlamaz.
- `crates/pdftouch-app`, `pdftouch-pdfium`, `pdftouch-doc`, `pdftouch-pdf`,
  `pdftouch-core`'un
  **kaynak** dosyaları (örnek dökümcü eklemek serbest, `src/` değişmez) — bir aşama
  işi onlara dokunuyor olabilir.

## Takıldı

(Bir iş yarıda kaldıysa buraya iki satır: hangi iş, nerede tıkandı.)
