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
| Yol B (B0–B8) | bekliyor | `egui` arayüz, `lopdf`, yazdırma, paketleme |

Ön koşul olarak sırası dışında taşınanlar: `matrix`, `kinds` (yorumlayıcı bunlara
bağlıydı) ve `fonts`'un veri kısmı (`FontInfo` sorguları; kurulum kısmı A4/1'de geldi).

## `PageModel`: nesne modelinin bekleyen kalemleri

`editor.rs` taşındı; PDF **nesne modeline** bağlı yerler `PageModel` trait'inin
arkasında duruyor ve gerçek uygulaması `lopdf` ile B0'da gelecek:

0. `add_resource`: yeni fontu/XObject'i sayfanın `/Font`, `/XObject` kovasına koymak
   (A4/4'te `PageModel`'e eklendi, uygulaması B0'da).
1. Kurucu: sayfanın `/Contents` akışlarını okumak, `/Resources`'ı bulmak.
2. `_alpha_state`: `/ExtGState` içine `/GSaN` sözlüğü eklemek (opaklık, 3. değişmez).
3. `set_page_box`: `/MediaBox`, `/CropBox`.
4. `commit`: düzenlenmiş baytları akışa geri yazmak.

Okuma tarafı A4/2'de kapandı: `Resources::xobject_dict` ve `ext_gstate` sözlüğü verince
`xobject_kind`, `image_info`, `base_size` ve `opacity` kendiliğinden çalışıyor.

A4/3 buna bir kalem daha ekledi: **font gömme**. `truetype::embedding()` Type0 sözlüğünün
bütün sayılarını hesaplıyor, `Type0Embedding::matches` eski gömüyü tanıma kuralını
tutuyor; B0'da yapılacak tek şey sözlükleri yazmak ve sayfaları gezerek `matches`'i
sormak (`find_embedded`).

A4/5 iki kalem daha ekledi: `resource` (bir kaynak adının arkasındaki PDF nesnesini
vermek) ve `add_clip_resource` (yapıştırılan kaynağı hedef sayfaya koymak — aynı nesne
zaten o adla duruyorsa yeniden kullanmak, yoksa `copy_foreign` ile kopyalayıp
`free_clip_name`'in verdiği adla eklemek). `alpha_state`'in B0'daki uygulaması Python'un
kuralını izlemeli: `/GSa1`, `/GSa2`... diye yürü, anahtarları yalnızca `/Type`, `/ca`,
`/CA` olan ve değerleri eşleşen ilkini **yeniden kullan**, yoksa ilk boş numarayı
`/ExtGState`'e **ekle** (karşılaştırma dökümcüsü `dump_clips.rs` bunu birebir taklit ediyor).
Panonun Windows tarafı (`to_bytes`/`from_bytes`, düz metin ve tek görüntü biçimleri) B7'de.

## Çekirdekte henüz karşılığı olmayanlar

- `imagedoc.py`.
- Tüm arayüz (`ui/`, ~3.700 satır) ve yazdırma.

## Tekrarlanmayanlar

Bu dosya yalnızca **açık kalemleri** tutar. Tekrar etmemek için:

- Python ↔ Rust **bilinen sapmaları** ve A5'ten sonra düzeltilecekler: `docs/DURUM.md`.
- Python sürümünden devralınan **bilinen sınırlar**: `.claude/CLAUDE.md`.
- Biten işler: `git log` ve testler.
