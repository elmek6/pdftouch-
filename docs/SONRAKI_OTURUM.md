# Sonraki oturum — özet devir notu (2026-10-18, A4 bitti)

Bu dosya yeni bir oturumun **ilk okuyacağı özet**. Ayrıntı için sıra:
`.claude/CLAUDE.md` (kurallar) → `docs/DURUM.md` (durum) → `docs/RUST_GECIS.md` (şartname)
→ `docs/YAPILACAKLAR.md` (açık kalemler) → `tools/README.md` (doğrulama).

## Nerede kaldık

**Yol A'nın çekirdek taşıması bitti.** Qt'siz çekirdeğin on bir modülü Rust'ta ve her biri
Python sürümüyle davranış olarak birebir aynı olduğu karşılaştırmayla kanıtlandı:

`lexer`, `kinds`, `matrix`, `interpreter`, `editor`, `fonts`, `encodings`, `objinfo`,
`truetype`, `insert`, `clipboard`.

- **285 test** geçiyor, `cargo fmt --check` ve `cargo clippy --all-targets -- -D warnings`
  temiz, `Derle.bat` baştan sona yeşil.
- **Sekiz karşılaştırma betiği** de temiz (`lexer` ve `fontlar` belgelenmiş sapmalarını
  ayrı sayıp `GERCEK FARK YOK` diyor, diğer altısı `FARK YOK`).
- **Bağımlılık sıfır**: `pdftouch-core`'un `[dependencies]` bölümü boş.
- Son commit'ler: `96cb360` (A4/5 clipboard), `11ecd7d` (DURUM.md commit numarası).
- Henüz **çalıştırılabilir program yok**; arayüz Yol B'de yazılacak, `Derle.bat` bunu söylüyor.
- Python projesine **dokunulmadı** (tek istisna: kullanıcının istediği
  `src/docs/RUST_GECISINDE_BULUNANLAR.md` rapor dosyası).

## Ne kadarı kaldı

Python tarafında program kodu ~8.075 satır (çekirdek 2.121 + arayüz 5.944 + giriş 10).

| Alan | Durum |
|---|---|
| Çekirdek (`core/`, 2.121 satır) | **%96 bitti** — yalnızca `imagedoc.py` (92 satır) kaldı, o da B0'a bağlı |
| Arayüz + yazdırma (`ui/`, 5.944 satır) | **%0** — Yol B (B1–B8) |
| **Toplam** | kabaca **%25** |

Satır sayısı yanıltıcı olabilir: çekirdek işin **zor** kısmıydı (PDF içerik akışı
cerrahisi, font gömme, 7 değişmez), arayüz hacimli ama daha düz bir iş.

## Sırada ne var

1. **A5 — ölçüm raporu.** Yol A'nın son maddesi. Python ile Rust çekirdeğini aynı girdide
   ölçüp **sohbette** raporlamak (harici doküman/sayfa açma): çözümleme + düzenleme hızı,
   test süresi, satır sayısı. Dağıtım boyutu ancak Yol B'den sonra anlam taşır, o zamana
   bırakılabilir. Ölçüm derlemi `tools/` betiklerinin ürettiği **sentetik** sayfalardan
   gelir; gerçek belge kullanılmaz (7. değişmez).
2. **B0 — gerçek PDF nesne modeli** (`lopdf` + `pdfium`). A4 boyunca bilinçli olarak
   ertelenen her şey burada bağlanır. Çekirdek bunları zaten trait sınırında bekliyor:
   - `interpreter::Resources`: `xobject_dict`, `ext_gstate`, `font`.
   - `editor::PageModel`: kurucu (`/Contents` + `/Resources`), `add_resource`,
     `resource`, `add_clip_resource`, `alpha_state`, `set_page_box`, `write_content`,
     `commit`.
   - `truetype::embedding()` sayıları hesaplıyor, **sözlükleri yazmak** ve sayfaları
     gezip `Type0Embedding::matches` sormak (`find_embedded`) B0'da.
   - Görüntü dosyasını çözüp XObject kurmak (Pillow → `image` crate), `copy_foreign`.
   - `alpha_state` Python'un kuralını izlemeli: `/GSa1`, `/GSa2`... yürü, anahtarları
     yalnızca `/Type`, `/ca`, `/CA` olan ve değerleri eşleşen ilkini **yeniden kullan**,
     yoksa ilk boş numarayı `/ExtGState`'e **ekle**. (`examples/dump_clips.rs` bunu
     birebir taklit ediyor, oradan bakılabilir.)
   - `imagedoc.py` de burada karşılığını bulur.
   - `vendor/pdfium.dll` git dışıdır ve B0'da gelir.

## Değişmeyen kurallar (her oturumda geçerli)

- Türkçe konuş, raporları sohbette ver, harici sayfa/doküman açma.
- Proje klasörü dışına izinsiz erişme; tek istisna Python sürümünü **okumak**. Dışarıdan
  font/PDF arama yasak — gereken örnek **kodla üretilir**.
- Kişisel veri (`tests/data/DHL01.pdf`, `ss/`) ekrana basılmaz, bu depoya kopyalanmaz.
- Her bitmiş adımdan sonra testler + **yerel** git commit (Türkçe mesaj). Push yok.
- Köke yeni dosya konmaz; geçici dosyalar scratchpad'e.
- String anahtar yasağı (6. değişmez) ve diğer altı değişmez `.claude/CLAUDE.md`'de.
- Yeni bir modül taşındığında **karşılaştırma dökümcüsü + betik** şart: `examples/dump_*.rs`
  ile `tools/karsilastir_*.py` ikilisi geçişin güvenlik ağıdır.

## Nasıl doğrulanır (tek seferde)

```
Derle.bat                                     (fmt + clippy -D warnings + 285 test + release)
python tools\karsilastir_lexer.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_yorumlayici.py %TEMP%\pdftouch-dogrulama
python tools\karsilastir_editor.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_fontlar.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_objinfo.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_truetype.py    %TEMP%\pdftouch-dogrulama
python tools\karsilastir_insert.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_clipboard.py   %TEMP%\pdftouch-dogrulama
```
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
