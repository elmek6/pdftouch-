# Avare işler — paralel agent'lara verilebilecek, birbirinden bağımsız küçük işler

Bu dosya **ana oturumun yolunu kesmeyen** işleri tutar. Her iş tek başına anlaşılır, tek başına
doğrulanır ve tek bir commit'le kapanır. Arayüzün kendisi (iced penceresi, `pdftouch-iced`) buraya girmez.
2026-10-25/26'da temizlendi: biten işler (AV-1…AV-18) silindi,
anlatıları `git log`'da. Bir iş bitince satırı buradan silinir, `DURUM.md`'ye tek satır yazılır.

## Kurallar (zorunlu)

1. Önce `AGENTS.md` → `docs/DURUM.md` oku; doğrulama betikleri için `tools/README.md`.
2. Türkçe konuş, commit mesajı Türkçe; arayüz metni basit İngilizce.
3. **İşi üstlendiğini önce commit et:** `Durum: boş` → `Durum: alındı (<kısa ad>)`. Bitince
   `Durum: bitti (<commit>)`. İki agent aynı işe girmez.
4. **Yalnızca işin "Dokunulacak dosyalar" listesine dokun.** Başkası gerekiyorsa işi bırak, nedenini
   "Takıldı"ya yaz. Yeni crate açarsan katmanını `AGENTS.md` tablosuna ve
   `crates/pdftouch-iced/tests/layers.rs`'e de yaz.
5. Proje klasörü dışına çıkma; tek istisna Python sürümünü **okumak**
   (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`). İnternetten indirme yok; örnek dosya **kodla üretilir**.
6. Kişisel veri (`tests/data/DHL01.pdf`, `ss/`) basılmaz, kopyalanmaz; metin hash ile karşılaştırılır.
7. String anahtar yok (6. değişmez): sabit küme → `enum`, çok değer → `struct`.
8. Bitirmeden önce `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
   temiz. Uzun komutlara `timeout 90`.
9. Yerel commit, push yok. Kalıp: `AV-<n>: <tek satır>` + gövde + doğrulama satırı.
10. Testsiz iş bitmiş sayılmaz; yeni betik `FARK YOK` (ya da bilinen sapma + `GERCEK FARK YOK`) basar
    ve `tools/README.md`'ye bir paragraf + çalıştırma satırı + beklenen çıktı eklenir.
11. Takılırsan uydurma: işi `Durum: boş`a çevir, "Takıldı"ya iki satır yaz.

**Yapma:** `Derle.bat`, `Cargo.lock`, `.gitignore`, `.claude/` değiştirmek; köke dosya koymak;
Python projesine yazmak; yeni bağımlılık eklemek (kullanıcı kararı); `vendor/pdfium.dll`'i depoya
koymak (PDFium'lu testler DLL yokken atlanıp geçmeli); crate'lerin `src/` dosyalarını değiştirmek
(örnek dökümcü `examples/` eklemek serbest); birden çok işi tek commit'e karıştırmak.

Dökümcü biçimi: var olanları izle (`crates/pdftouch-core/examples/dump_truetype.rs`): float **ham
bit**, metin hex. Python tarafında Qt'ye bağlı bir şey gerekiyorsa `QApplication` açılmaz; o vaka
derleme konmaz ve nedeni betiğin başındaki "sözleşmeler"e yazılır. **Elle kopyalanmış beklenen değer
karşılaştırma sayılmaz.**

## İşler

(Şu an açık iş yok. 2026-10-26'da AV-9, 10, 11, 13–17 bitti; anlatıları `git log`'da, betikler
`tools/README.md`'de. Yeni iş eklenirse kalıp: `### AV-<n> — <ad> · <zorluk> · Durum: boş` +
ne yapılacağı + **Dokunulacak:** dosya listesi.)

## Takıldı

(Bir iş yarıda kaldıysa buraya iki satır: hangi iş, nerede tıkandı.)
