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
| A4 `objinfo`, `truetype`, `insert`, `clipboard` | **sırada** | ayrıntı: `docs/DURUM.md` |
| A5 ölçüm ve rapor | bekliyor | Python vs Rust hız, test süresi, boyut |
| Yol B (B0–B8) | bekliyor | `egui` arayüz, `lopdf`, yazdırma, paketleme |

Ön koşul olarak sırası dışında taşınanlar: `matrix`, `kinds` (yorumlayıcı bunlara
bağlıydı) ve `fonts`'un veri kısmı (`FontInfo` sorguları; kurulum kısmı A4/1'de geldi).

## `PageModel`: nesne modelinin bekleyen dört kalemi

`editor.rs` taşındı; PDF **nesne modeline** bağlı dört yer `PageModel` trait'inin
arkasında duruyor ve gerçek uygulaması `lopdf` ile B0'da gelecek:

1. Kurucu: sayfanın `/Contents` akışlarını okumak, `/Resources`'ı bulmak.
2. `_alpha_state`: `/ExtGState` içine `/GSaN` sözlüğü eklemek (opaklık, 3. değişmez).
3. `set_page_box`: `/MediaBox`, `/CropBox`.
4. `commit`: düzenlenmiş baytları akışa geri yazmak.

## Çekirdekte henüz karşılığı olmayanlar

- `objinfo.py`, `truetype.py`, `insert.py`, `clipboard.py`.
- Tüm arayüz (`ui/`, ~3.700 satır) ve yazdırma.

## Bilinen sapmalar (Python ↔ Rust, bilinçli ve test edilmiş)

- `i64`'ü aşan tamsayı: Python tam değeri korur, Rust `f64`'e düşer. PDF'te tamsayılar
  32 bit olduğu için böyle bir akış zaten geçersiz.
- Eğik çizgisi düşmüş sözlük değeri (`<< /CS RGB >>`): Python'un `serialize`'ı `TypeError`
  ile çöküyor, Rust bunu ad olarak okuyup `/RGB` diye yazıyor.
- `PageObject` artık fontun kendisine referans tutmuyor; font, kaynak adından
  (`state.font`) yeniden sorulur. Davranış aynı, sahiplik daha basit.
- `/ToUnicode` CMap'inde **32 bitten geniş karakter kodu** (`<1000000000>`): Python
  haritasında tutar, Rust fontu yüklemez. Yasal bir CMap'te kod en çok 4 bayttır.

## Python sürümünden devralınan bilinen sınırlar

- Alt küme fontlarda yalnızca belgede zaten bulunan karakterler yazılabilir.
- Kopyalanan nesne etiketlemeyi (marked content) ve metin kırpmasını (Tr 4-7) taşımaz.
- Pano: nesneler PDFTouch biçimi + düz metin + tek görüntünün pikselleri; çizim/dikdörtgen
  için resim konmaz. Yapıştırma sırası: PDFTouch nesneleri > görüntü > metin.
- PDFium'un açamadığı sayfalar boş ve salt okunur gösterilir.
