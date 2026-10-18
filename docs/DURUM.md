# DURUM — nerede kaldık (2026-10-18, B0/3 belge katmanı bitti)

Yeni bir oturum bu dosyayı okuyarak kaldığı yerden devam edebilir. Sıra:
**.claude/CLAUDE.md** (kurallar) → **bu dosya** (durum) → **RUST_GECIS.md** (şartname)
→ **YAPILACAKLAR.md** (açık kalemler) → **tools/README.md** (doğrulama).

`docs/` yalnızca bu üç dosyayı tutar. 2026-10-18'de `SONRAKI_OTURUM.md` (DURUM'un
kopyasıydı), `AVARE_ISLER.md` (altı kalemi de bitti) ve `TEST_ENVANTERI.md` bu dosyaya
katlanıp silindi; eski halleri `git log`'da.

## Tek paragrafta

Python/PySide6 PDF nesne düzenleyicisinin (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`,
~7.900 satır) Rust'a yeniden yazımı. Qt'siz çekirdeğin **lexer, interpreter, editor**,
**fonts**, **objinfo**, **truetype**, **insert** ve **clipboard** katmanları bitti, yani
**A4 kapandı**; hepsinin Python sürümüyle davranış olarak birebir aynı olduğu
karşılaştırmayla kanıtlandı. **373 test** geçiyor. A5 ölçümü de bitti; Yol B başladı:
**B0/1** ile PDF nesne modeli `lopdf` üzerinden bağlandı, yani A4 boyunca trait
sınırında bekleyen `Resources` ve `PageModel` artık gerçek bir dosyayla çalışıyor;
**B0/2a** ile font gömme kapandı — bir TrueType fontu artık gerçekten dosyaya
yazılıyor ve eski gömü bulunup yeniden kullanılıyor — **B0/3** ile de belge katmanı:
sayfa işlemleri, geri alma yığınları, sürüm sayaçları ve kaydetme.
Henüz çalıştırılabilir bir program **yok** — arayüz B1'de gelir. Python sürümü çalışan yedek olarak duruyor ve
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
| A4/1 `fonts` kalanı (185 → 581 satır) + `encodings` | `498f3e2` | 1.404 vaka / 24.588 satır, 1 bilinen sapma |
| A4/2 `objinfo` (94 → 249 satır) | `1223736` | 858 vaka / 880 satır, **fark yok** |
| A4/3 `truetype` (317 → 744 satır) | `7c067ca` | 46 font / 580 satır, **fark yok** |
| A4/4 `insert` (172 → 320 satır) | `b323081` | 1.560 ekleme / 4.460 satır, **bayt birebir** |
| A4/5 `clipboard` (268 → 428 satır) | `96cb360` | 198 vaka / 1.095 satır, **fark yok** |
| A5 ölçüm raporu | `cdd9461` | sentetik derlem; çözümleme 3,2×, düzenleme 9,1× |
| B0/1 nesne modeli (`pdftouch-pdf`) | `176e057` | 22 test; dosyalar test içinde kodla üretiliyor |
| B0/2a font gömme (`embed.rs`) | bu commit | `karsilastir_gomme.py`: 7 font + 11 vaka / 304 satır, 1 bilinen sapma |
| B0/3 belge katmanı (`pdftouch-doc`) | bu commit | `karsilastir_belge.py`: 17 vaka / 633 satır, 1 bilinen sapma |
| Avare işler AV-1…AV-6 (B6 yazdırma yerleşimi, B5 ayar anahtarları, `pagerange`, doğrulama turu, ikon iskeleti, test envanteri) | `ff3fcea` | +19 test; yerleşim ve anahtar adları Python'la karşılaştırıldı |

A2 iptal edildiği için sıra A0 → A1 → A3 → A4 → A5 (**hepsi bitti**) → **Yol B**,
şu an B0/3 bitti, sırada **B0/4** (PDFium); B0/2b (görüntü çözme) bilinçli
olarak sonraya bırakıldı.

## Dosya düzeni

```
Derle.bat                       fmt + clippy + test + release; exe gelince kısayolları yeniler
Cargo.toml / Cargo.lock         workspace (edition 2024, resolver 3), lock commit edilir
.claude/CLAUDE.md               kurallar ve 7 değişmez
docs/DURUM.md                   bu dosya
docs/RUST_GECIS.md              aşama şartnamesi (iş emri)
docs/YAPILACAKLAR.md            aşama durumu + açık kalemler + paralel agent kuralları
tools/                          Python ile karşılaştırma betikleri (güvenlik ağı, bkz. tools/README.md)
crates/pdftouch-core/
  src/lexer.rs                  bayt aralıklı tokenizasyon + serileştirme
  src/kinds.rs                  Kind enum'u (ayrımcıları FPDF_PAGEOBJ_* değerleri)
  src/matrix.rs                  Matrix / Decomposed
  src/fonts.rs                  FontInfo: sorgular + font sözlüğünden kurma, ToUnicode CMap
  src/encodings.rs              cp1252 / mac_roman tabloları, /Differences glif adları
  src/interpreter.rs            Operator / Paint / ClipRule / GState / PageObject / ObjectData
                                + Resources trait'i (xobject_dict, ext_gstate, font)
  src/editor.rs                  PageEditor, TextEdit, PathStyle, Rgb, PageModel trait'i
  src/objinfo.rs                ImageInfo / base_size / opacity, DictResources
  src/truetype.rs               TTF/TTC okuma, scan_file/scan_folder, Type0Embedding
  src/insert.rs                 yeni metin/görüntü/çizgi/dikdörtgen, Placement/Point
  src/clipboard.rs              kopyala/yapıştır: snippet, Clip, rewrite, to_front/to_back
  src/pagerange.rs              parse_page_range, PageSize, Anchor, InfoField (AV-3)
  examples/dump_*.rs            karşılaştırma dökümcüleri (7 tane)
  tests/*.rs                    testlerin çoğu (9 dosya)
crates/pdftouch-pdf/            lopdf üzerine nesne modeli (convert, workspace, page, pages, file, embed)
crates/pdftouch-doc/            belge katmanı: geri alma, sayfa işlemleri, sürüm sayaçları (B0/3)
crates/pdftouch-print/          Qt'siz yazdırma yerleşimi — B6'nın yarısı (AV-1)
crates/pdftouch-settings/       tipli ayar anahtarları, Python'daki saklanan adlar (AV-2)
assets/icons/                   FatCow atıf metni; ikon dosyaları kullanıcı onayıyla gelir (AV-5)
```

## A4 — hepsi bitti

`core/`'ın tamamı geçti. Her modül kendi commit'i, her modülden sonra `tools/` betikleriyle
Python karşılaştırması yapıldı:

1. ~~`fonts.py`'nin kalanı~~ — **bitti** (A4/1). `/ToUnicode` CMap çözümü, `/Differences`
   ve glif ad tablosu, cp1252 + mac_roman tabloları, Type0 `/W` dizileri, `FontTable`
   (`load_fonts` karşılığı). CMap, `regex` bağımlılığı yerine Python'un dört düzenli
   ifadesini birebir taklit eden elle yazılmış bir tarayıcıyla okunuyor: `beginbfchar` /
   `endbfchar` düz metin olarak aranıyor, sayaç yok sayılıyor, entry'ye benzemeyen her şey
   atlanıyor. (Kendi `lexer`'ımız burada **daha katı** olurdu: Python'un okuduğu bozuk bir
   CMap'i reddeder, tek haneli hex'i de hata yerine sıfırla doldurur — karşılaştırma
   bozulurdu.) Font sözlüğü `FontDict` ile geliyor; `lopdf` onu B0'da dolduracak.
2. ~~`objinfo.py`~~ — **bitti** (A4/2). `ImageInfo` (piksel, renk uzayı, bit, sıkıştırma,
   maske), `base_size` (görüntü 1x1, form `/BBox`), `opacity` (`/ExtGState` → `ca`/`CA`).
   Nesne modeli `Resources` trait'ine iki sorgu eklenerek karşılandı: `xobject_dict` ve
   `ext_gstate`; `xobject_kind` artık `xobject_dict`'ten türüyor, yani B0'da `lopdf`
   yalnızca sözlük vermekle yükümlü. `PageModel::opacity`'nin saplaması kalktı, varsayılanı
   gerçek uygulama. Testler için `DictResources` (elle kurulan sayfa kaynakları).
3. ~~`truetype.py`~~ — **bitti** (A4/3). TTF/TTC tablo dizini, `name`/`head`/`hhea`/
   `hmtx`/`maxp`/`OS2`/`post`, cmap biçim 4 ve 12, `.ttc` yüzünün ayrı bir `.ttf` olarak
   yeniden kurulması (`program()`), `scan_file`/`scan_folder`, `/ToUnicode` CMap üretimi.
   **`ttf-parser` kullanılmadı, doğrudan çevrildi**: cmap tercih sırası, `.ttc` yeniden
   kurma ve PostScript ad süzgeci bu programın kendi kararları; bir crate bunları
   taşımaz ve karşılaştırma bozulurdu. Bağımlılık hâlâ sıfır.
   `embed()`'in PDF nesnesi yazan kısmı B0'a bırakıldı: `embedding()` **bütün sayıları**
   hesaplıyor (`Type0Embedding`), `find_embedded`'in kuralı `Type0Embedding::matches`
   olarak duruyor, sayfaları gezmek B0'da. Fontlar `tests/ttf_util.py` ile **kodla**
   üretildi; dışarıdan hiçbir font okunmadı.
4. ~~`insert.py`~~ — **bitti** (A4/4). `add_text` (çok satır, satır arası `LEADING`,
   iki baytlı fontta hex dizge, renk kırpma), `add_image`, `add_line`, `add_rect`,
   `upright` (döndürülmüş sayfada dik duran yönler) ve `image_dpi`. Kaynak ekleme
   `PageModel::add_resource` ile trait'e taşındı (`ResourceCategory` enum'u, adlar
   `/Fpe1`, `/Impe1`...); `PageModel`'e ayrıca `type Resource` eklendi — çekirdek PDF
   nesnesinin içine bakmaz, modelin verdiği tanıtıcıyı geri verir. Görüntü dosyasını
   çözmek (Pillow → `image` crate) ve XObject'i kurmak B0'da.
5. ~~`clipboard.py`~~ — **bitti** (A4/5). `snippet` (nesneyi kendi CTM'si, grafik
   durumu, metin durumu ve yürürlükteki kırpma yollarıyla `q`...`Q` içinde yeniden kurma),
   `copy_object`/`copy_objects`, `paste`/`paste_all` (ad çakışmasında `_c1`, `_c2`...,
   aynı sayfaya her yapıştırmada 10 pt kayma), `to_front`/`to_back`. Kaynak taşıma
   `PageModel::resource` + `add_clip_resource` ile trait'e taşındı; `Clip<R>` kullandığı
   kaynakların **adını** taşır, nesnesini sahiplenmez. PDF nesnelerini bir taşıyıcı dosyaya
   kopyalamak (`copy_foreign`) B0'da, panoya `to_bytes`/`from_bytes` ile çıkmak B7'de.
   Python gibi metin kırpması (`Tr` 4-7), etiketleme ve isteğe bağlı içerik taşınmaz.

A4'ün büyük kısmı PDF nesne modeline dayandığı için `editor.rs`'teki `PageModel`
yaklaşımı sürdürüldü: saf mantık + trait sınırı burada, gerçek uygulama B0'da `lopdf` ile.
B0'ın borçlu olduğu şeyler `docs/YAPILACAKLAR.md`'de madde madde duruyor.

## A5 bitti — ölçüm raporu

Ölçüm, `tools/karsilastir_yorumlayici.py` ve `tools/karsilastir_editor.py` içindeki
üreticilerden gelen sentetik derlemde yapıldı; gerçek belge kullanılmadı. Derlem 4.069
çözümleme vakası / 284.002 bayt ve 1.100 düzenleme senaryosundan oluşur. Beş sıcak tur
medyanında uçtan uca çözümleme Python'da 2,11 sn, Rust'ta 0,67 sn (3,2×); düzenleme
Python'da 3,30 sn, Rust'ta 0,36 sn (9,1×) sürdü. Python çekirdeği 12 dosyada 1.844,
Rust çekirdeği 12 dosyada 6.110 fiziksel satırdır. Dağıtım boyutu, çalıştırılabilir
program henüz olmadığından B8'e bırakıldı.

## B0/1 bitti — gerçek nesne modeli

Yeni crate **`crates/pdftouch-pdf`** (`176e057`), dört modül:

- **`convert`** — `lopdf` nesnesi → çekirdeğin `Object`'i. Referanslar çözülür
  (32 derinlik sınırı; döngü ya da olmayan nesne `null` olur, şartnamenin dediği gibi),
  akış kendi sözlüğüne iner (`/Width`, `/Subtype`, `/BBox` oradadır).
- **`workspace`** — taşıyıcı dosya ve `ResourceHandle`. Python'un `holder` yaklaşımı
  birebir: kopyalanan kaynak taşıyıcı dosyaya park eder (`copy_foreign`), böylece pano
  kaynak belge kapandıktan sonra da yaşar. `PageModel::Resource` `Copy` olmak zorunda
  olduğu için tutamaç `(DocumentId, ObjectId)` çiftinden oluşuyor — nesnenin kendisi
  taşınmıyor, 6. değişmez korunuyor.
- **`page`** — `Resources` + `PageModel`'in tamamı. Miras alınan `/Resources`
  `/Parent` zinciri izlenerek bulunur; **eklemeden önce** sayfa kendi kopyasını alır,
  yani bir sayfaya kaynak eklemek kardeş sayfayı değiştirmez (Python'un kuralı, testli).
  `alpha_state` `/GSa1`, `/GSa2`... diye yürür, anahtarları yalnızca `/Type`/`/ca`/`/CA`
  olan ve değerleri eşleşen ilkini yeniden kullanır, yabancı bir `/GSa1`'i atlar
  (3. değişmez). Kaynak sözlükleri bir kez okunup çekirdeğin `Dict`'ine çevrilir ve her
  eklemeden sonra yeniden okunur — Python'un font yeniden yüklemesinin karşılığı, yeni
  eklenen font anında düzenlenebilir.
- **`file`** — açma (şifreli dosya dahil), `to_bytes` (render hep bunun ürettiğini görür),
  diske kaydetme. Kaydetme hedefin yanındaki geçici dosyadan geçer, yarım PDF kalmaz.
  Tek içerik akışı yerinde yazılır (sıkıştırılmışsa yine sıkıştırılır), çok akışlı sayfa
  tek akışa iner — Python'un `commit`'i.

## B0/2a bitti — font gömme

`crates/pdftouch-pdf/src/embed.rs`: `truetype::embedding()`'in hesapladığı bütün sayılar
artık gerçek PDF nesnesi oluyor. Yazılanlar Python'un `embed()`'iyle aynı: Type0
(Identity-H) font sözlüğü → `/DescendantFonts[0]` CIDFontType2 (`/W [0 [...]]`, `/DW`,
`/CIDToGIDMap /Identity`) → font tanımlayıcısı (`/Flags`, `/FontBBox`, `/ItalicAngle`,
`/Ascent`, `/Descent`, `/CapHeight`, `/StemV`, `/FontFile2` + `/Length1`, bir de bizim
işaretimiz `/PDFTouchEmbedded`) ve `/ToUnicode` akışı. Font programı ile CMap akışı
sıkıştırılıyor (`/Length1` sıkıştırmadan **önceki** uzunluk, PDF'in istediği gibi).

`find_embedded` sayfaları gezer, her sayfanın `/Font` kovasındaki her indirekt girdiyi
çekirdeğin kuralına (`Type0Embedding::matches`) sorar ve ilk kabul edileni döndürür —
Python'un araması birebir bu. `PdfFile::embed_font` bu ikisini birleştirir ve
`insert::add_text`'in beklediği tutamacı verir, yani aynı fontla ikinci kez metin
yazmak font programını ikinci kez taşımaz.

Doğrulama yeni bir betikte: `tools/karsilastir_gomme.py` + `examples/dump_gomme.rs`
(yazılan sözlük ağacı + 11 vakada `find_embedded`), bkz. `tools/README.md`.

**Bağımlılık:** `lopdf 0.45`, varsayılan özellikler kapalı. `image` ve `font_embedding`
**alınmadı**: görüntü çözme ve font gömme kendi kodumuzda kalmalı, yoksa Python'la aynı
sonucu vermesi garanti edilemez. Buna rağmen lopdf geçişli olarak **58 crate** getiriyor;
`pdftouch-core` hâlâ **sıfır bağımlılıkta**.

Bunun üstüne B0/3'te belge katmanı geldi (aşağıda).

## B0/3 bitti — belge katmanı

Yeni crate **`crates/pdftouch-doc`** (`Document`) ve nesne modeli tarafında
**`pdftouch-pdf/src/pages.rs`**. İş bölümü: sayfa ağacı cerrahisi `pages.rs`'te,
geri alma/sürüm/kaydetme `Document`'ta — `lib.rs`'in B0/1'de verdiği söz böyleydi.

**İki tür değişiklik, iki tür geri alma adımı** (4. ve 5. değişmez):

- **Tek sayfa düzenlemesi** (`Document::edit`): adım o sayfanın içerik akışı baytları +
  kendi sayfa kutuları. Yalnızca o sayfanın sürümü artar, epoch artmaz, öteki sayfaların
  render önbelleği geçerli kalır. Değişiklik hata verirse sayfa eski haline döner.
- **Sayfa işlemi** (`Document::page_op`): adım bütün dosyanın baytları. Sayfa indeksleri
  kaydığı için **bütün editörler atılır** ve epoch artar. Hiçbir şey değişmediyse
  (kaydedilen baytlar aynıysa) adım kaydedilmez — Python'un kuralı.

Sayfa işlemleri: boş sayfa ekleme, başka dosyadan sayfa ekleme (diskten de), silme
(en az bir sayfa kalır), çoğaltma (kopya kendi içerik akışını sahiplenir, biri
düzenlenince öteki değişmez), taşıma, döndürme (yalnızca 90'ın katları), sayfa kurulumu
(üç çapa + içeriği `q ... cm`/`Q` ile sığdırma), sayfa düzeni, belge bilgisi (`/Info`,
Latin-1 dışı metin UTF-16'ya gider), sayfa çıkarma ve kaydetme.

**Sayfa ağacı düzleştirilir**: bir işlemden önce sayfanın miras aldığı `/Resources`,
`/MediaBox`, `/CropBox`, `/Rotate` sayfanın kendisine yazılır, sonra tek bir `/Pages`
düğümü kurulur. Böylece bir sayfa taşındığında ya da kardeşi silindiğinde aynı görünür.
pikepdf (qpdf) bunu dosyayı açar açmaz yapıyor; biz ilk işlemde yapıyoruz — görünen kutu
ikisinde de aynı, `page_boxes_effective` bu soruyu soruyor.

**`PdfFile::reload`** eklendi: geri alma dosyayı baytlardan yeniden kuruyor ama
**kimliğini korumak zorunda** — pano bir belgeden kopyalandığını hatırlıyor, geri
almadan sonra o belge hâlâ aynı belge. Testle korunuyor.

Render tarafı **`Viewer` trait'inin** arkasında duruyor (`page_changed`/`file_changed`);
B0/4'te PDFium onu dolduracak. `page_changed` "tek sayfayı kendi başıma gösteremedim"
diyebilir, o zaman belge bütün dosyayı yeniden yükletir — Python'un kaplama (overlay)
başarısız olunca yaptığı şey.

Doğrulama: `tools/karsilastir_belge.py` + `examples/dump_belge.rs`. 17 vakada
(düzenleme, geri al/ileri al, ekle/sil/çoğalt/taşı/döndür, çapa, sığdırma, dönmüş sayfa,
düzen, bilgi, miras, karışık) her işlemden sonra sayfa sayısı, her sayfanın içerik akışı
(bayt birebir), kutuları, `/Rotate`'i, sayfa sürümü, bilgi alanları, kirlilik, sürüm,
epoch ve geri al/ileri al durumu karşılaştırıldı: 633 satır, 1 bilinen sapma.

## B0/2b bilinçli olarak sonraya bırakıldı — görüntü çözme

Kullanıcı kararı (2026-10-18): proje tamamen Rust'a geçecek, ama her şey tek seferde
geçirilmek zorunda değil; bazı parçalar sonraya bırakılabilir. Görüntü çözme bu yüzden
B0/2'den ayrıldı ve **B0/2b** diye beklemeye alındı.

Kapsamı: `insert::add_image`'in beklediği görüntü XObject'ini kurmak (`image_xobject`:
JPEG'i olduğu gibi `DCTDecode` gömme, gerisini piksele çözüp `FlateDecode` + alfa varsa
`/SMask`) ve `imagedoc.py` (bir görüntü dosyasını kare başına bir sayfa olan PDF gibi
göstermek). Çekirdek tarafı hazır: `insert::add_image` ve `objinfo::ImageInfo` duruyor,
eksik olan tek şey piksel veren bir çözücü.

**Açık karar** (B0/2b'ye başlamadan sorulacak): `image` crate'i alınsın mı (bağımlılık
artar, Python/Pillow ile aynı sonucu vermesi garanti değil), yoksa JPEG olduğu gibi
gömülüp yalnızca PNG kendimiz mi çözülsün? B0/3 bu karara bağlı değildi ve bitti; B0/4
de değil, sıra ona geçti.

## Ne kadarı kaldı

Python tarafında program kodu ~8.075 satır (çekirdek 2.121 + arayüz 5.944 + giriş 10).

| Alan | Durum |
|---|---|
| Çekirdek (`core/`, 2.121 satır) | **%96 bitti** — yalnızca `imagedoc.py` (92 satır) kaldı, B0/2b'ye bağlı |
| Belge katmanı (`ui/document.py`) | **Qt'siz yarısı bitti** (`pdftouch-doc`); PDFium yarısı (render, nesne sınırları, kaplamalar) B0/4 |
| Yazdırma (`ui/printing.py`, 198 satır) | yerleşim aritmetiği **bitti** (`pdftouch-print`); Qt/yazıcı yarısı B6 |
| Ayarlar (`ui/settings.py`, 88 satır) | anahtar adları **bitti** (`pdftouch-settings`); depolama B5 |
| Arayüzün geri kalanı (`ui/`, ~5.600 satır) | **%0** — B1–B8 |
| **Toplam** | kabaca **%35** |

Satır sayısı yanıltıcı olabilir: çekirdek işin **zor** kısmıydı (PDF içerik akışı
cerrahisi, font gömme, 7 değişmez), arayüz hacimli ama daha düz bir iş.

## Python testlerinin Rust karşılıkları

Python testlerinin gerçek konumu `src/tests/`. Satır sayıları Python dosyalarından.

| Python testi | Satır | Rust karşılığı / bağlı aşama |
|---|---:|---|
| `test_clipboard.py` | 216 | `pdftouch-core/tests/clipboard.rs` |
| `test_image.py` | 186 | yok — B0/2b (görüntü çözme); yapıştırma kısımları B6/B7 |
| `test_insert.py` | 197 | `pdftouch-core/tests/insert.rs`, `tests/truetype.rs` |
| `test_lexer.py` | 51 | `pdftouch-core/tests/lexer.rs`, `tests/interpreter.rs` |
| `test_overlay.py` | 115 | yok — B0/4 (PDFium render, kaplamalar) |
| `test_pages.py` | 192 | `pdftouch-doc/tests/document.rs` + `src/pagerange.rs` |
| `test_printing.py` | 253 | kısmi — `pdftouch-print/tests/printing.rs`; yazıcı/iletişim kutusu B6 |
| `test_shell_integration.py` | 117 | yok — B8 (Windows kabuk/kayıt defteri) |
| `test_surgical.py` | 239 | kısmi — `tests/editor.rs`, `tests/interpreter.rs`; PDFium sırası B0/4 |
| `test_text_edit.py` | 104 | `pdftouch-core/tests/editor.rs` |
| `test_ui.py` | 1027 | **Rust karşılığı olmayacak** — şartname gereği |

## Bilinen sapmalar (bilinçli, test edilmiş)

1. **`i64`'ü aşan tamsayı** Python'da tam korunur, Rust'ta `f64`'e düşer. PDF'te
   tamsayılar 32 bit olduğu için böyle bir akış zaten geçersiz.
2. **Eğik çizgisi düşmüş sözlük değeri** (`<< /CS RGB >>`): Python'un `serialize`'ı
   `TypeError` ile çöküyor, Rust bunu ad olarak okuyup `/RGB` diye yazıyor.
   (Python tarafındaki hata raporlandı, bkz. aşağısı.)
3. **`PageObject` fontun kendisine referans tutmuyor**; font kaynak adından
   (`state.font`) yeniden sorulur. Davranış aynı, sahiplik daha basit.
4. **32 bitten geniş karakter kodu** (`/ToUnicode` içinde `<1000000000>`): Python
   haritasında tutar (oraya hiçbir gösterme işlemi ulaşamaz), Rust fontu hiç yüklemez.
   Yasal bir CMap'te kod en çok 4 bayt olduğu için böyle bir CMap zaten geçersiz.
   `karsilastir_fontlar.py` bunu bilinen sapma olarak ayrı sayar (42 vaka).

5. **`objinfo`'da sayı beklenen yerde sayı olmayan değer**: `/Width`, `/Height`,
   `/BitsPerComponent` için Python `int()` ile, `/ca`, `/CA` için `float()` ile
   `TypeError` atıp çöker. Rust bir görüntüleyicinin yaptığını yapar: ilk üçünü 0 sayar,
   son ikisini atlayıp önceki değeri korur. Yalnızca bozuk dosyalarda görülür;
   karşılaştırma derlemine konmadı.
6. **`/ColorSpace` ya da `/Filter`'da ad/tamsayı olmayan değer** (gerçek dosyada
   görülmez): Python `str()`'ini basar, Rust PDF sözdizimi olarak yazar — `true` ↔
   `True`, `(x)` ↔ `x`. Derlemde ad, ad dizisi ve tamsayı var; gerisi konmadı.

7. **`/ToUnicode` üretiminde tek başına vekil karakter** (bir cmap `0xD800`'ü bir glife
   eşlerse): Python `chr(cp).encode('utf-16-be')` ile `UnicodeEncodeError` atıp çöker,
   Rust o girdiyi atlar. Geçerli bir fontta vekil aralığı eşlenmez.

8. **Dosya düzeyinde bayt birebirlik B0'dan sonra yoktur** (yapısal, kabul edilmeli).
   Python pikepdf ile, Rust `lopdf` ile yazıyor; iki yazıcının nesne sırası, xref biçimi
   ve sıkıştırma kararları farklıdır. Bayt birebirlik **içerik akışında** korunuyor —
   onu zaten çekirdek cerrahi olarak üretiyor ve B0 yalnızca taşıyor. B0'ın güvenlik ağı
   bu yüzden "aç → kaydet → yeniden aç" turunda **içerik akışlarının ve nesne
   sayısının** değişmemesi; dosya hash'i değil (`objects.rs` iki testle bunu tutuyor).

9. **`lopdf` gerçel sayıyı `f32` tutar.** Nesne modelindeki sayılar (sayfa kutuları,
   `/BBox`, görüntü ölçüleri) bu hassasiyete iner. Genişletme en kısa ondalık gösterim
   üzerinden yapılıyor, yani dosyadaki `419.53` yine `419.53` okunuyor; 7 anlamlı
   haneden uzun bir sayı (`419.527559055`) kısalır. İçerik akışı sayıları **buradan
   geçmez** (editör baytla çalışır), 3 pt'nin yüz binde biri görsel fark yaratmaz.
   Tam sayı olan değer tam sayı olarak yazılır (`0`, `0.0` değil).

10. **Sıkıştırma bombası sınırı** (`MAX_STREAM`, 512 MiB): Python'da sınır yok, Rust
    hem dosya açılırken (nesne/xref akışları) hem içerik akışı okunurken sınır koyuyor.
    Gerçek bir belgenin çok üstünde; bu, Rust'ın bilinçli olarak **daha katı** olduğu
    tek yer.

11. **Sayfanın `/Font` kovasındaki dolaysız font sözlüğü** (indirekt olmayan): Python
    onu da kendi gömüsü sayıp yeniden kullanır, Rust atlar ve yeni bir gömü yazar. Kaynak
    tutamacı nesne numarasıdır (6. değişmez: `Copy` olmak zorunda), dolaysız bir sözlüğün
    numarası yoktur. Zararı gömünün bir kez daha yazılması; testle korunuyor.

12. **Birbirinin bayt birebir kopyası olan iki sayfanın yerini değiştirmek**: "hiçbir şey
    değişmedi" sınavı iki tarafta da kaydedilen dosya baytlarının karşılaştırılmasıdır,
    ama yazıcılar farklı. qpdf nesneleri sayfa sırasına göre yeniden numaralandırdığı
    için aynı iki sayfanın yeri değişince dosya aynı kalır (Python adım kaydetmez),
    `lopdf`'te kalmaz (Rust adım kaydeder). Kuralın kendisi aynı; yalnızca tam kopya
    sayfalarda görülür. `karsilastir_belge.py` bunu bilinen sapma olarak ayrı sayar.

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
- **Bozuk bir `/W` ya da `bfrange` aralığı programı kilitleyebilir:** `[0 4000000000 500]`
  ya da `<0000> <ffffffff> <0041>` dört milyar kayıt üretmeye kalkar. İkisi de aynı
  şekilde davranıyor; sınır koymak A5'ten sonra ikisine birlikte eklenmeli.
- **Adı ad olmayan `/BaseFont`** (`/BaseFont (Arial)`): Python `str()` alıp ilk karakteri
  atıyor (`rial`), Rust adsız sayıyor. Yalnızca bozuk dosyalarda görülür; karşılaştırma
  derlemine konmadı.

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
Derle.bat                                     (fmt + clippy -D warnings + 373 test + release)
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
```
Onu da `FARK YOK` demeli; `lexer`, `fontlar`, `gomme` ve `belge` ek olarak "bilinen sapma" satırı basar
(2 / 1050 / 6 / 10 satır) ve `GERCEK FARK YOK` ile biter.
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
