# WIN_GECIS — Slint'ten gerçek Windows denetimlerine geçiş (dal `win-gecis`)

Kullanıcı kararı 2026-12-12: arayüz Slint'ten **gerçek Windows denetimlerine** (Win32: menü,
araç çubuğu, ListView/TreeView, diyalog) taşınacak. Amaç: Windows gibi görünüm, keskin yazı,
kendiliğinden açılan menüler, kısa derleme, küçük exe (tahmin 29 MB → 8–12 MB). Saf Rust kalır.
Geçişi **basit avare ajanlar** sırayla yapar; yönetici (Opus) en sonda gözden geçirir.

## 0. Önce bunu oku — kurallar (zorunlu, istisnasız)

1. **Çalışma klasörü yalnızca:** `C:\DEPO-1\FIXED\pl\Rust\PDF Touch+\.worktrees\win`
   (dal `win-gecis`). Bütün komutları **bu klasörde** çalıştır. Üst klasöre (`PDF Touch+` kökü,
   dal `main`) **hiçbir şey yazma**; orada başka bir ajan çalışıyor.
2. `git checkout`, `git switch`, `git merge`, `git rebase`, `git reset --hard`, `git push`,
   `git worktree`, dal açma/silme **YASAK**. Yalnızca `git add <dosya>` + `git commit`.
3. **Paralel ajan çalıştırma YASAK.** Agent/Task aracı kullanma, alt ajan açma. İşi kendin yap.
4. **Bir oturumda tek aşama.** Aşağıdaki tabloda `Durum: boş` olan **ilk** aşamayı al.
   Önündeki aşama `bitti` değilse başlama. `DUR` yazan yerde dur, sonrakine geçme.
5. Aşamayı almadan önce bu dosyada o aşamanın satırını `Durum: alındı` yap ve **yalnızca bu
   dosyayı** commit et (`WIN: <aşama> alındı`). Bitince `Durum: bitti (<commit>)` yaz.
6. Yalnızca aşamanın **"Dokunulacak dosyalar"** listesindekilere dokun. Başka dosya gerekiyorsa
   dur, "Takıldı" bölümüne iki satır yaz, aşamayı `Durum: boş`a çevir, commit et, bitir.
7. `AGENTS.md`'nin bütün kuralları geçerli: Türkçe konuş ve commit et; üretim kodunda `unwrap`,
   `expect`, `panic!`, `unreachable!`, girdiye bağlı `[i]` indeksi **yok** (`get()`, `?`);
   string anahtar yok (enum/struct); `unsafe` yalnızca Windows FFI çağrısının çevresinde, her
   `unsafe` bloğun üstünde `// SAFETY:` satırı.
8. **Çekirdeğe dokunma:** `pdftouch-core`, `-pdf`, `-doc`, `-pdfium`, `-mcp`, `-print`,
   `-settings` crate'lerinin `src/`'si değişmez. Python klasörü yalnızca okunur.
9. **Yeni dış bağımlılık YASAK.** Kullanılacak tek Windows paketi zaten projede olan
   `windows-sys` (sürüm `0.61`); gerekirse yalnızca onun `features` listesine özellik eklenir.
   `winsafe`, `native-windows-gui`, `rfd` (yeni kodda), `winit`, `slint` (yeni kodda) yok.
10. İnternetten indirme, proje dışına çıkma, tam ekran görüntüsü alma yok. Örnek PDF kodla
    üretilir. Kişisel veri (`DHL01.pdf`, `ss/`) yok.
11. **Görsel benzetme yapma** (renk, piksel, boşluk ayarı). Yalnızca işlevsel doğru çalışsın.
    Görsel karşılaştırmayı yönetici yapar. Pencere görüntüsü gerekiyorsa yalnızca uygulama
    penceresini `target\tmp\win-ekran\` altına kaydet.
12. Takılırsan **uydurma**, "Takıldı"ya yaz. Bir hatayı 3 denemede çözemezsen dur.

### Her aşamanın sonunda (hepsi temiz olmadan `bitti` deme)

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
(Bash'ta `export PATH="$USERPROFILE/.cargo/bin:$PATH"`; ilk derleme uzun sürer, komutu arka
planda çalıştır, 10 dk'dan uzun komuta takılı deme.) W0a'dan sonra ayrıca
`cmd //c ".\Derle.bat --qe --hizli < nul"` temiz olmalı ve Slint programı eskisi gibi açılmalı.
Açtığın pencereleri kapat: `taskkill //IM pdftouch.exe //F`, `taskkill //IM pdftouch-w.exe //F`.
Commit kalıbı: `WIN-<aşama>: <tek satır Türkçe>` + gövde (ne yapıldı, nasıl doğrulandı) +
`Co-Authored-By:` satırı (ortamın verdiği).

## 1. Hedef yapı

```
L3.8  pdftouch-ui    pencere kütüphanesi BİLMEYEN arayüz mantığı (bugün pdftouch-app içinde):
                     action, menu, controller, dialogform, view, shell, keymap, tabs, ...
L4    pdftouch-app   bugünkü Slint programı (pdftouch.exe) — W5'e kadar çalışır kalır
L4    pdftouch-win   yeni Win32 programı (pdftouch-w.exe), yalnızca windows-sys
```
`pdftouch-ui` slint/rfd/winit bilmez. `pdftouch-app` ile `pdftouch-win` birbirine bağlanmaz;
ikisi de `pdftouch-ui`'yi kullanır. Her davranış yine `Action` verisinden okunur (menü, araç
çubuğu, kısayol aynı listeden).

## 2. Aşamalar

### W0a — Arayüz mantığını ayrı crate'e taşı (`pdftouch-ui`)
**Durum: boş**

Ne: `crates/pdftouch-app/src/` içindeki Slint/rfd/winit bilmeyen modülleri yeni
`crates/pdftouch-ui/` crate'ine **taşı** (`git mv`), davranış değişmez. Slint bilenler
(`slintapp.rs`, `slintmenu.rs`, `main.rs`, `appicon.rs`'in `slint::Window` kullanan kısmı) ve
`rfd` kullanan kod `pdftouch-app`'te kalır. Hangi dosyanın ne kullandığını `grep -n "slint\|rfd"`
ile bul; yalnızca yorumda geçen `slintapp` adı engel değildir (yorumu düzelt). `pdftouch-app`
`pub use pdftouch_ui::*;` benzeri yeniden dışa aktarmayla eski yolları korusun ki değişiklik az
olsun. Testler (`crates/pdftouch-app/tests/`) modülüyle birlikte taşınır; Slint isteyenler
(`screens.rs` gibi) kalır.
Dokunulacak dosyalar: `crates/pdftouch-app/**`, `crates/pdftouch-ui/**` (yeni), kök
`Cargo.toml` (workspace üyesi), `Cargo.lock`, `crates/pdftouch-app/tests/layers.rs` (katman
tablosu: `pdftouch-ui` = L3.8, izinli dış bağımlılıkları `windows-sys`, `png`,
`clipboard-win`), `AGENTS.md` (yalnızca katman tablosuna bir satır), bu dosya.
Bitti ölçütü: kontroller temiz, `Derle.bat --hizli` temiz, Slint programı açılıyor ve bir PDF
açılabiliyor; test sayısı taşımadan önceki ile aynı (önce ve sonra `cargo test 2>&1 | grep
"test result"` toplamını commit gövdesine yaz).

### W0b — Win32 iskelet pencere (`pdftouch-win`, `pdftouch-w.exe`)
**Durum: boş**

Ne: yeni crate `crates/pdftouch-win` (bin adı `pdftouch-w`), yalnızca `windows-sys` +
`pdftouch-ui` + alt katmanlar.
- Ana pencere; **gerçek Win32 menü çubuğu** `pdftouch_ui::menu` listesinden kurulur
  (alt menüler, ayraçlar, kısayol metni sağda, `Availability`'ye göre gri).
- Kısayollar `keymap`'ten bir hızlandırıcı tablosuyla (`CreateAcceleratorTable`).
- Araç çubuğu (`TOOLBARCLASSNAME`, 32 bit ImageList) `icons`'tan; durum çubuğu.
- Sayfa alanı: `render` ile PDFium'un çizdiği bit eşlem `StretchDIBits`/`SetDIBitsToDevice` ile
  çizilir, kaydırma çubuklu; Fit Page / Fit Width / yakınlaştırma.
- File > Open: `IFileOpenDialog` (COM, `windows-sys` `Win32_UI_Shell`) — rfd yok.
- Manifest: Per-Monitor-V2 DPI + Common Controls 6 (`build.rs` + `winresource` ya da `.rc`;
  `winresource` zaten projede, yeni bağımlılık sayılmaz).
- Komut: menü/araç çubuğu tıklaması → `Action` → controller. Henüz pencere karşılığı olmayan
  komut sessizce yok sayılır (çökmez).
Dokunulacak dosyalar: `crates/pdftouch-win/**` (yeni), kök `Cargo.toml`, `Cargo.lock`,
`crates/pdftouch-app/tests/layers.rs` (`pdftouch-win` = L4, dış bağımlılık `windows-sys`,
`winresource` yalnızca build), `AGENTS.md` (tabloya bir satır), bu dosya.
Ölç ve aşağıdaki "Ölçümler" tablosuna yaz: `cargo build --release -p pdftouch-win` exe boyutu;
temiz release derleme süresi; bir satır değiştirince yeniden derleme süresi; aynıları
`pdftouch-app` için.
Bitti ölçütü: `cargo run -p pdftouch-win` pencere açıyor, menüler fareyle gezilince
kendiliğinden açılıyor, Open ile bir PDF (kodla üretilmiş) görünüyor, kaydırma ve zoom çalışıyor.

### DUR — kullanıcı kararı
W0b bitince **dur**. Kullanıcı ve yönetici exe boyutuna, derleme süresine ve görünüme bakıp
"devam" derse bu satır `onaylandı` olur. Bu satır `onaylandı` değilse W1'e başlama.
**Durum: bekliyor**

### W1 — Paneller
**Durum: boş**
Özellik paneli (ListView rapor görünümü ya da TreeView; `panelstate`), küçük resim şeridi
(`thumbs`, `strip`), belge sekmeleri (`tabs`; Win32 Tab Control), bul çubuğu, sürekli kaydırma,
View/Edit kipi düğmesi. Dokunulacak: `crates/pdftouch-win/**`, bu dosya.

### W2 — Edit kipi
**Durum: boş**
Nesne seçme, çoklu seçim, sürükleyerek taşıma, tutamaçla boyutlandırma, sayfa üstü işaretler
(`marks`, `gesture`), klavye (ok, Tab), pano (`sysclip`), sürükle-bırak dosya (`WM_DROPFILES`),
sağ tık menüsü (`TrackPopupMenu`). Dokunulacak: `crates/pdftouch-win/**`, bu dosya.

### W3 — Diyaloglar
**Durum: boş**
Tek bir üretici: `dialogform::Form`/`Field` verisinden Win32 diyaloğu kurar (her `Kind` için bir
denetim: Static, Edit, ComboBox, Button/Radio/Check, renk = `ChooseColor`, resim = owner-draw).
Olaylar aynı `Event`'lerle `dialogform::handle`'a gider. Bütün diyaloglar bununla gelir.
Dokunulacak: `crates/pdftouch-win/**`, bu dosya.

### W4 — Print penceresi ve önizleme
**Durum: boş**
`printdialog`/`printform`/`printjob`/`winprint` mantığı aynen; önizleme owner-draw.
Dokunulacak: `crates/pdftouch-win/**`, bu dosya.

### W5 — Settings, canlı MCP kipi, cila
**Durum: boş**
Settings, açık/koyu tema (koyu menü Win32'de sınırlı: olmayanı "Takıldı"ya yaz), `--live` MCP
köprüsü (`live`, `pipe`), pencere boyutunun saklanması, tek tuşla açılış. Slint'in silinmesi ve
`Derle.bat`'ın `pdftouch-w`'yi derlemesi **kullanıcı kararıdır**: yapma, yalnızca hazır olduğunu yaz.
Dokunulacak: `crates/pdftouch-win/**`, bu dosya.

## 3. Ölçümler

| Ölçüm | pdftouch-app (Slint) | pdftouch-win (Win32) |
|---|---|---|
| release exe (MB) | 29 (2026-12-10) | |
| temiz release derleme (dk) | | |
| bir satır sonrası derleme (sn) | | |

## 4. Takıldı

(boş)
