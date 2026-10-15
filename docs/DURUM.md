# DURUM — nerede kaldık (2026-10-15)

Yeni bir oturum bu dosyayı okuyarak kaldığı yerden devam edebilir. Sıra:
**.claude/CLAUDE.md** (kurallar) → **bu dosya** (durum) → **RUST_GECIS.md** (şartname).

## Tek paragrafta

Python/PySide6 PDF nesne düzenleyicisinin (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`,
~7.900 satır) Rust'a yeniden yazımı. Qt'siz çekirdeğin **lexer, interpreter ve editor**
katmanları bitti ve Python sürümüyle davranış olarak birebir aynı olduğu
karşılaştırmayla kanıtlandı. **140 test** geçiyor. Henüz çalıştırılabilir bir program
**yok** — arayüz Yol B'de yazılacak. Python sürümü çalışan yedek olarak duruyor ve
**değiştirilmiyor** (tek istisna: istenerek eklenen rapor dosyası, aşağıda).

## Kullanıcı kararları (tartışmaya kapalı)

1. Rust kodu **ayrı depoda** (`PDF Touch+`), Python projesi olduğu gibi kalır,
   yalnızca okunur. **A2 (PyO3 köprüsü) iptal.**
2. Arayüz **saf Rust**: `eframe` + `egui`, dosya diyalogları `rfd`.
3. **Aşamalı**: her aşama sonunda çalışan bir şey + yerel commit. Push yok.
4. **Tip güvenliği önemli** (kullanıcı 2026-10-15'te yineledi): string anahtar/sözlük
   yok, sabit küme → `enum`, çok değer → `struct`. Boş olabilen alan yığını yerine
   veri taşıyan `enum` varyantı.
5. Kullanıcı komut satırı kullanmak istemiyor: kökteki **`Derle.bat`** çift tıklanır.

## Biten aşamalar

| Aşama | Commit | Doğrulama |
|---|---|---|
| A0 iskelet, lint'ler, `Derle.bat`, lokal git | `0d20414`, `788fc0c` | `Derle.bat` baştan sona denendi |
| A1 `lexer` (303 → 968 satır) | `5e5f883` | 3.863 vaka / 10.399 satır, 1 belgelenmiş sapma |
| A3 ön koşulları `matrix`, `kinds`, `fonts` (veri kısmı) | `788fc0c`, `121b61c` | yorumlayıcı karşılaştırmasıyla birlikte |
| A3/1 `interpreter` (244 satır) | `121b61c` | 4.069 vaka / 14.046 satır, **fark yok** |
| A3/2 `editor` (331 satır) | `f12911e` | 1.100 senaryo / 5.786 satır, **bayt birebir fark yok** |

A2 iptal edildiği için sıra A0 → A1 → A3 → **A4** → A5 → Yol B.

## Dosya düzeni

```
Derle.bat                       fmt + clippy + test + release; exe gelince kısayolları yeniler
Cargo.toml / Cargo.lock         workspace (edition 2024, resolver 3), lock commit edilir
.claude/CLAUDE.md               kurallar ve 7 değişmez
docs/DURUM.md                   bu dosya
docs/RUST_GECIS.md              aşama şartnamesi (iş emri)
docs/YAPILACAKLAR.md            aşama durumu + açık kalemler
tools/                          Python ile karşılaştırma betikleri (güvenlik ağı, bkz. tools/README.md)
crates/pdftouch-core/
  src/lexer.rs                  bayt aralıklı tokenizasyon + serileştirme
  src/kinds.rs                  Kind enum'u (ayrımcıları FPDF_PAGEOBJ_* değerleri)
  src/matrix.rs                  Matrix / Decomposed
  src/fonts.rs                  FontInfo sorguları (kodlar, genişlik, decode/encode)
  src/interpreter.rs            Operator / Paint / ClipRule / GState / PageObject / ObjectData
  src/editor.rs                  PageEditor, TextEdit, PathStyle, Rgb, PageModel trait'i
  examples/dump_{tokens,objects,edits}.rs   karşılaştırma dökümcüleri
  tests/{lexer,interpreter,editor}.rs       140 testin çoğu
```

## Sırada: A4

`core/`'dan kalanlar. Her modül kendi commit'i, her modülden sonra `tools/` betikleriyle
(ya da yeni bir dökümcüyle) Python karşılaştırması:

1. **`fonts.py`'nin kalanı** — `FontInfo`'yu bir PDF font sözlüğünden kurma:
   `/ToUnicode` CMap çözümü (`beginbfchar` / `beginbfrange`), `/Differences` ve glif ad
   tablosu, cp1252 + mac_roman tabloları, Type0 `/W` genişlik dizileri. **Not:** CMap
   ayrıştırması için kendi `lexer`'ımız kullanılabilir — CMap PostScript benzeri olduğu
   için `tokenize()` `beginbfchar`'ı operatör, `<hex>`leri işlenen olarak verir; Python
   regex kullanıyor. Bu, hazır bir `regex` bağımlılığından kurtarır.
2. **`objinfo.py`** — `ImageInfo`, `base_size`, `opacity`. `opacity` zaten `PageModel`
   trait'inde imzalı; gerçek uygulaması PDF nesne modeli isteyecek.
3. **`truetype.py`** — TTF/TTC tablo okuma, fontun tamamını Type0 olarak gömme.
   `ttf-parser 0.25` ya da doğrudan çeviri. Karşılaştırma fontu `tests/ttf_util.py`'nin
   ürettiği fonttan gelir; **dışarıdan font arama yasak.**
4. **`insert.py`** — yeni metin/görüntü/çizgi/dikdörtgen (`append_isolated` hazır).
5. **`clipboard.py`** — nesne kopyala/yapıştır, grafik durumu + kaynak taşıma, ad
   çakışmasında yeniden adlandırma. PDF nesne modeli ister.

A4'ün büyük kısmı PDF nesne modeline dayandığı için, `editor.rs`'teki `PageModel`
yaklaşımı sürdürülmeli: saf mantık şimdi + trait sınırı, gerçek uygulama B0'da `lopdf`
ile. Sonra **A5**: ölçüm raporu (Python vs Rust hız, test süresi, dağıtım boyutu).

## Bilinen sapmalar (bilinçli, test edilmiş)

1. **`i64`'ü aşan tamsayı** Python'da tam korunur, Rust'ta `f64`'e düşer. PDF'te
   tamsayılar 32 bit olduğu için böyle bir akış zaten geçersiz.
2. **Eğik çizgisi düşmüş sözlük değeri** (`<< /CS RGB >>`): Python'un `serialize`'ı
   `TypeError` ile çöküyor, Rust bunu ad olarak okuyup `/RGB` diye yazıyor.
   (Python tarafındaki hata raporlandı, bkz. aşağısı.)
3. **`PageObject` fontun kendisine referans tutmuyor**; font kaynak adından
   (`state.font`) yeniden sorulur. Davranış aynı, sahiplik daha basit.

## A5'ten sonra düzeltilecek (şimdi bilinçli olarak Python'la aynı bırakıldı)

Bunlar Python'da da var; şimdi düzeltilse bayt birebir karşılaştırma bozulur ve
geçişin güvenlik ağı kaybolur. **A5'ten sonra ikisinde birlikte** düzeltilmeli:

- **`Name::to_pdf()` kaçış yapmıyor:** `/A#20B` okunup `Name("A B")` olur, geri
  yazılınca `/A B` — yani iki belirteç. Adında boşluk/sınırlayıcı/`#` olan bir kaynak
  adı yeniden yazılırsa içerik akışı bozulur.
- **`cm`/`Tm` eksik işlenenle kısmi matris kuruyor:** `1 2 3 cm` →
  `Matrix(1,2,3,1,0,0)`; bir görüntüleyici bozuk `cm`'i yok sayar. Yedi işlenende ise
  talimat atlanıyor, yani davranış tutarsız.
- **`fmt_num` çok küçük sayıları sıfıra yuvarlıyor** (`1e-9` → `0`): sıfır olmayan ama
  çok küçük bir matris ölçeği tekil matrise dönüşüp nesneyi yok edebilir.
- **TJ dizisinde `true` sayı sayılıyor** (Python'da `isinstance(True, int)`). Zararsız.

## Python sürümünde bulunanlar

Kullanıcının isteğiyle Python projesine **tek bir dosya** eklendi (başka hiçbir şeye
dokunulmadı, commit edilmedi):
`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\docs\RUST_GECISINDE_BULUNANLAR.md`

İçinde 5 doğrulanmış hata (serialize çökmesi, ad kaçışı, `tokenize`'ın
`ContentSyntaxError` dışında hata fırlatması, sıfır yazı tipi boyutunda
`ZeroDivisionError`, `fmt_num` yuvarlama uçurumu), 3 belirsiz davranış ve küçük notlar
var; her biri tek satırlık yeniden üretme komutuyla.

## Nasıl doğrulanır

```
Derle.bat                                     (fmt + clippy -D warnings + 140 test + release)
python tools\karsilastir_lexer.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_yorumlayici.py %TEMP%\pdftouch-dogrulama
python tools\karsilastir_editor.py      %TEMP%\pdftouch-dogrulama
```
Üçü de `FARK YOK` demeli (lexer'da ek olarak "bilinen sapma: 1 satır").
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
