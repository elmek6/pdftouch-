# Yapılacaklar — PDF Touch+ (Rust)

Bağlam ve kurallar: **.claude/CLAUDE.md**. Aşama şartnamesi: **RUST_GECIS.md**.
Biten işler `git log`'da ve testlerde. Python sürümü (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`)
çalışan yedek olarak duruyor ve **değiştirilmiyor**.

## Aşama durumu

| Aşama | Durum | Not |
|---|---|---|
| A0 iskelet | **bitti** | workspace, lint'ler, `Derle.bat`, lokal git |
| A1 `lexer` | **bitti** | 3863 vakada Python ile karşılaştırıldı, 1 belgelenmiş sapma |
| A2 PyO3 köprüsü | **iptal** | kullanıcı kararı 2026-10-15: Python projesine dokunulmuyor |
| A3 `interpreter` | **bitti** | 4069 vakada karşılaştırıldı, fark yok (1. ve 2. değişmez) |
| A3 `editor` | **bitti** | 1.100 senaryoda bayt birebir aynı; nesne modeli `PageModel` trait'inde |
| A4/1 `fonts` (kalanı) | **bitti** | 1.404 vakada karşılaştırıldı, 1 belgelenmiş sapma |
| A4/2 `objinfo` | **bitti** | 858 vakada karşılaştırıldı, fark yok |
| A4/3 `truetype` | **bitti** | 46 fontta karşılaştırıldı, fark yok |
| A4/4 `insert` | **bitti** | 1.560 eklemede bayt birebir aynı |
| A4/5 `clipboard` | **bitti** | 198 vakada karşılaştırıldı, fark yok — **A4 kapandı** |
| A5 ölçüm ve rapor | **bitti** | Sentetik derlemde Python/Rust hız ve satır sayısı ölçüldü; dağıtım boyutu B8'e bırakıldı |
| B0/1 nesne modeli | **bitti** | `pdftouch-pdf` crate'i: `Resources` + `PageModel`'in `lopdf` uygulaması, 22 test |
| B0/2 font gömme + görüntü | bekliyor | `truetype::embedding()` sözlüklerinin yazılması, `find_embedded`, `imagedoc.py` |
| B0/3 belge katmanı | bekliyor | `Document`: sürüm/`epoch`, geri alma, sayfa işlemleri, kaydetme |
| B0/4 PDFium | bekliyor | render, nesne sınırları, `_single_page` kaplamaları, `vendor/pdfium.dll` |
| B1–B8 arayüz | bekliyor | `egui` kabuk, sayfa görünümü, paneller, yazdırma, pano, paketleme |

Ön koşul olarak sırası dışında taşınanlar: `matrix`, `kinds` (yorumlayıcı bunlara
bağlıydı) ve `fonts`'un veri kısmı (`FontInfo` sorguları; kurulum kısmı A4/1'de geldi).

## `PageModel`: nesne modeli bağlandı (B0/1)

`editor.rs` ve `interpreter.rs`'in trait sınırında bekleyen **her kalemi**
`crates/pdftouch-pdf/src/page.rs`'te gerçek uygulamasına kavuştu: kurucu (`/Contents`
akışlarını `
` ile birleştirir, miras alınan `/Resources`'ı `/Parent` zincirini
izleyerek bulur), `add_resource`, `resource`, `add_clip_resource`, `alpha_state`,
`set_page_box`, `write_content`, `xobject_dict`, `ext_gstate`, `font`.

**B0/1'de bilinçli olarak yapılmayanlar** (sırası geldi, aşağıdaki maddelerde):

- **Font gömme.** `truetype::embedding()` Type0 sözlüğünün bütün sayılarını hesaplıyor,
  `Type0Embedding::matches` eski gömüyü tanıma kuralını tutuyor; kalan iş sözlükleri
  `lopdf` nesnesi olarak **yazmak** ve sayfaları gezerek `matches`'i sormak
  (`find_embedded`). → **B0/2**
- **Görüntü dosyasını çözüp XObject kurmak** (Pillow → `image` crate) ve `imagedoc.py`.
  → **B0/2**
- **Sayfa işlemleri** (ekle/sil/çoğalt/taşı/döndür/sayfa düzeni), geri alma yığınları,
  `page_version`/`epoch`, belge bilgisi (`/Info`), sayfa çıkarma. → **B0/3**
- **PDFium**: render, nesne sınırları, `editable()` (1. değişmez: nesne sırası),
  `_single_page` kaplamaları ve `MAX_OVERLAYS`. → **B0/4**
- Panonun Windows tarafı (`to_bytes`/`from_bytes`, düz metin ve tek görüntü biçimleri)
  → **B7**.

## Çekirdekte henüz karşılığı olmayanlar

- `imagedoc.py` (B0/2).
- `document.py`'nin belge katmanı: geri alma, sayfa işlemleri, kaplamalar (B0/3, B0/4).
  Saf parçaları (`parse_page_range`, `PageSize`, `Anchor`, `InfoField`) avare iş **AV-3**.
- Tüm arayüz (`ui/`, 5.944 satır) ve yazdırma.

## Paralel çalışan agent'lara verilebilecekler

**docs/AVARE_ISLER.md** — ana iskeleti bloklamayan altı kalem (B6 yazdırma yerleşimi,
B5 ayar anahtarları, sayfa aralığı enum'ları, doğrulama turu, ikon iskeleti, test
envanteri). Her kalemin yanında dokunulmaz dosya listesi var.

## Tekrarlanmayanlar

Bu dosya yalnızca **açık kalemleri** tutar. Tekrar etmemek için:

- Python ↔ Rust **bilinen sapmaları** ve A5'ten sonra düzeltilecekler: `docs/DURUM.md`.
- Python sürümünden devralınan **bilinen sınırlar**: `.claude/CLAUDE.md`.
- Biten işler: `git log` ve testler.
