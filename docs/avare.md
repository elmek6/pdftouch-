# Avare işler — paralel agent'lara verilebilecek, birbirinden bağımsız küçük işler

Bu dosya **ana oturumun yolunu kesmeyen** işleri tutar. Her iş tek başına anlaşılır, tek başına
doğrulanır ve tek bir commit'le kapanır. Arayüzün kendisi (Slint kabuğu) buraya girmez.
2026-10-25/26'da temizlendi: biten işler (AV-1…AV-18) silindi,
anlatıları `git log`'da. Bir iş bitince satırı buradan silinir, `DURUM.md`'ye tek satır yazılır.

## Kurallar (zorunlu)

1. Önce `AGENTS.md` → `docs/DURUM.md` oku; doğrulama betikleri için `tools/README.md`.
2. Türkçe konuş, commit mesajı Türkçe; arayüz metni basit İngilizce.
3. **İşi üstlendiğini önce commit et:** `Durum: boş` → `Durum: alındı (<kısa ad>)`. Bitince
   `Durum: bitti (<commit>)`. İki agent aynı işe girmez.
4. **Yalnızca işin "Dokunulacak dosyalar" listesine dokun.** Başkası gerekiyorsa işi bırak, nedenini
   "Takıldı"ya yaz. Yeni crate açarsan katmanını `AGENTS.md` tablosuna ve
   `crates/pdftouch-app/tests/layers.rs`'e de yaz.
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

## WIN geçişi — sıradaki avare prompt'u (yönetici günceller; aşağıdakini olduğu gibi ver)

```
Sen WIN geçişinde W3a aşamasını yapan avaresin. Türkçe çalış.

Çalışma klasörü YALNIZCA: C:/DEPO-1/FIXED/pl/Rust/PDF Touch+/.worktrees/win (ters bölüyle: C:\DEPO-1\FIXED\pl\Rust\PDF Touch+\.worktrees\win; ".worktrees" önünde bölü işareti VAR) (git dalı win-gecis).
Bütün komutları orada çalıştır. Bu klasör dışında arama/okuma YASAK (find /, başka sürücü,
üst klasör). İzinli tek istisna: C:\DEPO-1\FIXED\pl\Phyton\PDFTouch'u yalnızca okumak.

Önce oku: AGENTS.md, docs/WIN_GECIS.md ("0. Önce bunu oku — kurallar" ve "W3a — Form → Win32
diyalog üreticisi"). Kurallar aynen geçerli, şu farklarla:
- GIT COMMIT YAPMA. git add de yapma. Değişiklikleri klasörde bırak; yönetici denetleyip
  commit eder. docs/ altındaki dosyalara dokunma (yönetici yazar).
- Alt ajan açma. Yalnızca W3a'yı yap.
- Fare/klavye kullanma, ekran görüntüsü alma.
- Var olan dosyaları baştan yazma; Edit ile yalnızca gereken yeri değiştir. Satır sonlarını
  (CRLF) değiştirme.

Başlangıç: W2c bitti. Bugüne kadar controller bir diyalog istediğinde (ör. kaydedilmemiş belgeyi
kapatma, Help > About) Win32 tarafında gösterilecek pencere yoktu. Bu aşama bunu çözer.

İş: crates/pdftouch-win/src/dialog.rs (yeni) — pdftouch-ui'nin dialogform::Form verisinden
çalışma anında Win32 diyalog kuran TEK üretici. Form'a özel kod yazma; her diyalog aynı
üreticiden geçer.
- Kalıcı (modal) pencere: sahibi ana pencere, açıkken ana pencere kapalı; kendi mesaj döngüsü
  ya da DialogBoxIndirectParamW (bellekte şablon) — hangisi daha basitse. IsDialogMessageW ile
  Tab sırası çalışsın; Enter = varsayılan (ok) düğme, Esc = iptal.
- Bu aşamadaki Kind türleri: Note, Error, Group (GroupBox), Rule (ayraç çizgi), Text (Edit),
  Password (ES_PASSWORD), Choice (ComboBox), Check, Radio, Button, Pair (kalın tuş | açıklama).
  Bilinmeyen tür (W3b'nin türleri: Multiline, Color, Picture, Steps, Progress, spin, side):
  çökmeden yerine "(not yet supported)" yazan bir Static koy.
- Yerleşim: Form'un satır/sütun bilgisinden, DPI'a göre ölçekli (GetDpiForWindow), Segoe UI
  9 pt (sistem ileti fontu, SystemParametersInfoW NONCLIENTMETRICS). Görünüm Slint programındaki
  diyaloglara benzesin (yalnızca oku: crates/pdftouch-app/src/slintapp.rs, ui/).
- Olaylar: düğme/değişiklik dialogform'un Event'lerine çevrilip Slint'teki aynı yola (controller)
  verilir; değerler Form'a geri yazılır. Bunun Slint'te nasıl yapıldığına bak, aynısını yap.
- Bağlantı: controller'ın "diyalog göster" isteği main.rs'te bu üreticiye gitsin (W1c'de
  kirli sekme kapatma diyaloğunun gösterilemediği not edilmişti; artık gösterilsin).
Deneme listesi (yönetici elle deneyecek, sen yalnızca açılış yolunu bağla): Help > Shortcuts,
Help > About, Password (şifreli PDF), Delete Pages, kaydedilmemiş belge (Save/Discard/Cancel).
Pencere-bağımsız yerleşim hesabını (satır yükseklikleri, sütun genişliği, DPI ölçeği, Kind →
denetim türü enum'u) ayrı fonksiyonlarda yap ve #[cfg(test)] testleri ekle.

Dokunulacak dosyalar: yalnızca crates/pdftouch-win/** (gerekirse kök Cargo.toml'da yalnızca
windows-sys features ve Cargo.lock). Çekirdek crate'lere ve pdftouch-ui'ye dokunma; orada
değişiklik gerekiyorsa dur ve raporda söyle.

Kod kuralları: üretim kodunda unwrap/expect/panic!/unreachable!/girdiye bağlı [i] yok (get(), ?);
string anahtar yok (enum/struct); her unsafe bloğun üstünde // SAFETY: satırı. Oluşturulan her
pencere/font/fırça yok edilsin (DestroyWindow, DeleteObject).

Bitirmeden önce hepsi temiz olmalı (Bash):
  export PATH="$USERPROFILE/.cargo/bin:$PATH"
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cmd //c ".\Derle.bat --qe --hizli < nul"
Sonra pdftouch-w'yi aç, 5 sn sonra tasklist ile çalıştığını gör, kapat:
  taskkill //IM pdftouch-w.exe //F ; taskkill //IM pdftouch.exe //F
Aşama sığmazsa biten kısmı derlenir ve testleri geçer halde bırak, kalanı raporda yaz.
3 denemede çözemediğin hata olursa uydurma, dur ve raporda söyle.

Raporun (kısa, Türkçe):
1. Değişen dosyalar ve yaklaşık satır sayısı (git diff --stat; yeni dosyalar dahil)
2. Ne yapıldı (madde madde; hangi Kind'lar çalışıyor)
3. Kontrollerin sonucu ve toplam test sayısı
4. Yönetici denetimi: elle denenecekler listesi
5. Takıldığın / eksik kalan yer
6. Önerilen commit mesajı: "WIN-W3a: <tek satır>"
```
