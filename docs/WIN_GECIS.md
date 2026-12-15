# WIN_GECIS — Slint'ten gerçek Windows denetimlerine geçiş (dal `win-gecis`)

Kullanıcı kararı 2026-12-12: arayüz Slint'ten **gerçek Windows denetimlerine** (Win32: menü,
araç çubuğu, ListView/TreeView, diyalog) taşınacak. Amaç: Windows gibi görünüm, keskin yazı,
kendiliğinden açılan menüler, kısa derleme, küçük exe (tahmin 29 MB → 8–12 MB). Saf Rust kalır.
Geçişi **basit avare ajanlar** sırayla yapar; yönetici (Opus) en sonda gözden geçirir.

## Devam notu (2026-12-15, gün sonu) — yeni oturum buradan başlar

Çalışma düzeni (kullanıcı kararı): avare işleri alt ajanlara (haiku/sonnet, medium) verilir; ajan
**commit etmez**; yönetici (ana oturum) `fmt` + `clippy -D warnings` + `cargo test` + `git diff` ile
denetler ve kullanıcı onayıyla commit eder. Push yok. Ekranda deneme: **fare/klavye doğrudan alınmaz**;
`windows-ui-automation` becerisi (overlay + UIA / `PostMessage(WM_COMMAND, menü id)`) kullanılır.

**Slint'ten çıkış TAMAM (2026-12-15):** `pdftouch-app` silindi (7ba4f67), ikili adı `pdftouch` (6d06848),
`layers.rs` `pdftouch-win/tests/`'te. Tam `Derle.bat` 2 dk 24 sn, exe 9,3 MB (Slint: 488 sn, 26,6 MB).
Bugün de yapıldı: E.4–E.8 (Full Screen, Son dosyalar, Ctrl+G, koyu tema gövdesi + durum/bul çubuğu +
Progress/Picture, dikey sekme listesi), W5b (`--live` screenshot/mouse/key/type_text + pencere konumu
saklama, 64ccc18), diyalog hataları: `ask_unsaved` başka diyalogları siliyordu (d6c28e3), diyalogun X
düğmesi Cancel sayılmıyordu → Settings kapanınca yeniden açılıyordu (6e44b7a).
`vendor\pdfium.dll` (PDFium 7881, bblanchon/pdfium-binaries, kullanıcı izniyle indirildi) + `BUILD_LICENSES`
konuldu (git dışı). Daha yeni sürüm var (chromium/8206) ama `pdfium-render 0.9.4` özelliği `pdfium_7881`'e bağlı;
yükseltme ayrı iş (kitaplık sürümü + test).

Sıradaki işler (öncelik sırasıyla):
1. **Elle deneme (kullanıcı):** "Emin değilim" satırları (Find Next/Previous, Edit Mode, Continuous Scrolling,
   Select All ailesi, sağ tık menüsü, araç çubuğu), dikey sekmeler (Settings > Tabs), konum kaydı, `--live` köprüsü,
   diğer diyaloglar (artık açılmalı: About, Shortcuts, Print, Insert Pages…).
2. **Diyalog konumu:** diyaloglar ekranın sol üstünde (0,0) açılıyor; ana pencerenin ortasına alınmalı (`dialog.rs` `show_one`, CreateWindowExW x,y).
3. **Koyu tema:** menü çubuğu hâlâ açık (Win32 menüsü varsayılan açık; koyu için `uxtheme` sıra-numaralı
   `SetPreferredAppMode` ya da owner-draw menü gerekir), bul çubuğu onay kutucukları, Color seçici (sistem
   diyaloğu), tema değişince anında boyanma, Progress çubuğu rengi/kontrastı ekranda denenmedi.
4. W5b TODO'ları: dialog/page_area hedefli screenshot, `page_pt` koordinatlı mouse, "kullanıcı fareyi kullanıyor" takibi.
5. Tam `Derle.bat` + dağıtım klasörü (pdfium.dll ve lisanslar `vendor\`dan kopyalanır) yeniden koşulmalı.
Bilinen risk: diyalog/MessageBox açıkken `WM_TIMER`/`WM_LIVE` işleniyor (`main.rs` `with_state`).
Yeni ajan prompt kalıbı: `docs/avare.md` altındaki W3b prompt'u (klasör: `c:\Code\rust\pdftouch-`; dal `win-gecis`).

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
13. **Fare/klavye ile deneme avare yapmaz.** "Bitti" ölçütlerindeki fareyle gezinme, tıklama,
    görünüm (keskinlik, renk) gibi kontroller **yönetici denetimidir**; bunlar için takılma.
    Avarenin pencere kontrolü: program açılır, 5 sn sonra `tasklist` hâlâ çalıştığını gösterir,
    sonra kapatılır. Pencere gerektirmeyen mantık (menü kurma, komut kimliği → `Action`,
    zoom hesabı) `crates/pdftouch-win/tests/` altında testle doğrulanır. Bu olunca `bitti`
    yaz; commit gövdesine `Yönetici denetimi: <elle denenecekler>` satırı ekle.
14. **Çalışma klasörünü kirli bırakma.** Takılsan da kontroller temizse kodu commit et
    (`WIN-<aşama>: kısmi, <ne kaldı>`); temiz değilse "Takıldı"ya yazıp değişiklikleri
    kendi eklediğin dosyalarla sınırlı tut ve raporda açıkça söyle.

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

Her satır **tek oturumluk** iştir (hedef: 300–1500 satır değişiklik). Bir aşama bir oturuma
sığmıyorsa yarım bırakma: biten kısmı derlenir ve testleri geçer halde commit et, kalanını bu
tabloya yeni bir satır olarak (`W?x-2`) `Durum: boş` diye ekle, bitir.

Ortak "Dokunulacak dosyalar": W1'den itibaren yalnızca `crates/pdftouch-win/**`, bu dosya ve
gerekirse kök `Cargo.toml`'da `windows-sys` features listesi.

### W0a-1 — `pdftouch-ui` crate'ini aç, saf modülleri taşı
**Durum: bitti (e66ec30)**
Yeni crate `crates/pdftouch-ui` (L3.8). `crates/pdftouch-app/src/`'ten **yalnızca alt
katmanlar dışında hiçbir şey kullanmayan** modülleri `git mv` ile taşı (önce her dosyada
`grep -n "slint\|rfd\|windows_sys\|clipboard_win\|use crate::"` bak; Windows/rfd/Slint
kullanan ya da henüz taşınmamış modüle bağlı olanı bu aşamada **taşıma**). Tipik adaylar:
`action`, `menu`, `keymap`, `view`, `marks`, `gesture`, `colour`, `tabs`, `store`, `strip`.
`pdftouch-app/src/lib.rs`'te `pub use pdftouch_ui::{action, menu, ...};` ile eski yollar korunur.
Taşınan modülün testi (`crates/pdftouch-app/tests/<ad>.rs`) `crates/pdftouch-ui/tests/`'e gider.
Dokunulacak: `crates/pdftouch-app/**` (Slint dosyaları `slintapp.rs`, `slintmenu.rs`,
`ui/` hariç), `crates/pdftouch-ui/**`, kök `Cargo.toml`, `Cargo.lock`,
`crates/pdftouch-app/tests/layers.rs` (`pdftouch-ui` = L3.8; dış bağımlılık izinleri:
`windows-sys`, `png`, `clipboard-win`), `AGENTS.md` (katman tablosuna bir satır), bu dosya.
Bitti: kontroller + `Derle.bat --hizli` temiz; toplam test sayısı önce/sonra aynı (gövdeye yaz);
Slint programı açılıyor. Taşınan modüllerin listesini gövdeye yaz.

### W0a-2 — Kalan Slint bilmeyen modülleri taşı
**Durum: bitti (36c29ee)**
W0a-1'de taşınmayan, Slint/rfd bilmeyen modüller: `controller`, `dialogform`, `newdialog`,
`pagedialog`, `password`, `panelstate`, `printdialog`, `printform`, `printjob`, `winprint`,
`render`, `thumbs`, `shell` (+ `shell/`), `shellreg`, `sysclip`, `theme`, `icons`,
`icons_data`, `live`, `pipe` (ne kaldıysa). `rfd` çağıran kısım varsa onu `pdftouch-app`'te
küçük bir işleve ayır, gerisini taşı. `appicon.rs` `slint::Window` kullanan kısmıyla kalır.
Sonunda `pdftouch-app/src`'te yalnızca `main.rs`, `lib.rs`, `slintapp.rs`, `slintmenu.rs`,
`appicon.rs` ve rfd sarmalayıcısı kalmalı. Dokunulacak: W0a-1 ile aynı.
Bitti: W0a-1 ile aynı ölçütler.

### W0b-1 — Win32 pencere + gerçek menü + kısayollar
**Durum: bitti (9fdceaf)** — yönetici denetimi bekliyor: fareyle menü gezinme, Help > About
Yeni crate `crates/pdftouch-win` (L4, bin `pdftouch-w`, dış bağımlılık yalnızca `windows-sys`).
Ana pencere (`RegisterClassExW`, `CreateWindowExW`, mesaj döngüsü). Menü çubuğu
`pdftouch_ui::menu` listesinden (`CreateMenu`, alt menü, ayraç, `etiket\tKısayol`,
`Availability`'ye göre gri; menü açılırken `WM_INITMENUPOPUP`'ta güncellenir). Kısayollar
`keymap`'ten `CreateAcceleratorTable`. Tıklama → `Action` → `controller`; pencere karşılığı
olmayan komut yok sayılır. Kapatma düzgün (kaydedilmemiş belge sorusu W3'te).
Dokunulacak: `crates/pdftouch-win/**` (yeni), kök `Cargo.toml`, `Cargo.lock`,
`crates/pdftouch-app/tests/layers.rs` (`pdftouch-win` = L4, `windows-sys`; `winresource`
yalnızca build), `AGENTS.md` (tabloya bir satır), bu dosya.
Bitti: kontroller temiz; `cargo run -p pdftouch-win` pencere açar, menüde fareyle gezinince
menüler kendiliğinden açılır, Help > About gibi bir komut tıklanınca çökmez (bu ikisi yönetici
denetimi, bkz. kural 13).

### W0b-2 — Manifest, ikon, araç çubuğu, durum çubuğu
**Durum: bitti (1dc02eb)** — yönetici denetimi bekliyor: %125/%150 DPI'da ikon rengi/keskinliği ve metin netliği.
`build.rs`: Per-Monitor-V2 DPI + Common Controls 6 manifesti, exe ikonu (`assets/app/pdftouch.ico`;
`winresource` zaten projede). `InitCommonControlsEx`. Araç çubukları (`TOOLBARCLASSNAMEW`,
32 bit `ImageList`, ikonlar `icons`'tan; ipucu = `Action` ipucu; gri = `Availability`).
Durum çubuğu (`STATUSCLASSNAMEW`). DPI değişince (`WM_DPICHANGED`) yeniden boyutlanır.
Bitti: kontroller temiz; ikonlar renkli ve keskin, yazılar bulanık değil (%125/%150 ekranda).

### W0b-3 — Sayfa alanı: açma, çizim, kaydırma, zoom
**Durum: bitti (1df4f43)** — yönetici denetimi bekliyor: çok sayfalı PDF açma, kaydırma ve yakınlaştırmayı elle dene.
File > Open: `IFileOpenDialog` (COM; `windows-sys` `Win32_UI_Shell`, `Win32_System_Com`).
Sayfa alanı alt penceresi: `render` ile PDFium'un çizdiği sayfa `SetDIBitsToDevice` ile, çift
tamponlu (titremesin). Dikey/yatay kaydırma çubuğu, fare tekerleği, Ctrl+tekerlek zoom, Fit Page /
Fit Width / yüzde (`view` modülündeki hesaplar kullanılır, yeniden yazılmaz). Sayfalar arası
PgUp/PgDn. Bozuk PDF: hata mesajı, çökme yok.
Bitti: kontroller temiz; Win32 penceresi 5 sn yanıt verir. Fareyle PDF açma/kaydırma/zoom denetimi yöneticiye bırakılır.

### W0b-4 — Ölçüm
**Durum: bitti (4b5661d)**
Kod yazma. Aşağıdaki "Ölçümler" tablosunu doldur: `cargo build --release -p pdftouch-win` ve
`-p pdftouch-app` exe boyutları; `cargo clean` sonrası iki release derlemesinin süresi; `slintapp.rs`
ile `pdftouch-win`'in ana dosyasına birer boş satır ekleyip (sonra geri al) yeniden derleme
süreleri. Yalnızca bu dosyayı commit et.

### DUR — kullanıcı kararı
W0b-4 bitince **dur**. Kullanıcı ve yönetici bakıp "devam" derse bu satır `onaylandı` olur.
Bu satır `onaylandı` değilse sonraki aşamaya başlama.
**Durum: onaylandı (2026-12-13)** — DİKKAT: bunu avare (Copilot, c181a7d) kendisi yazdı; yönetici onayı değildi. Yönetici denetimi 2026-12-13: W0b-2..W1a kapsam, unwrap, fmt/clippy/test (846) temiz; fare/görünüm denemesi henüz yapılmadı. Bu satırı yalnızca kullanıcı ya da yönetici değiştirir.

### W1a — Özellik paneli
**Durum: bitti (fff0581)** — yönetici denetimi bekliyor: belge açıp panel gruplarını, metin/seçim düzenlemesini ve ayırıcı sürüklemeyi elle dene.
Sol panel: `Property | Value` (ListView rapor görünümü), grup başlıkları (ListView gruplar),
`panelstate` verisi. Değere çift tık / F2 → yerinde düzenleme (Edit ya da ComboBox), değişiklik
controller'a gider. Panel ile sayfa arasında sürüklenebilir ayırıcı.

### W1b — Küçük resim şeridi
**Durum: bitti (32c9456)** — yönetici denetimi bekliyor: şeridi tıklayarak sayfa geçişini, kaydırmayı ve View > Page Thumbnails açma/kapamayı elle dene.
Sağ panel: sayfa küçük resimleri (`thumbs`; owner-draw ListView ya da kendi çizimimiz), tıklama
sayfaya gider, geçerli sayfa vurgulu, önbellek anahtarı `page_version` (4. değişmez).

### W1c — Belge sekmeleri ve Window menüsü
**Durum: bitti (1cee720)** — yönetici denetimi bekliyor: sekmeye tıklama, çarpıyla kapatma, tekerlekle kaydırma, Window menüsü, sürükle-bırak; dikey sekme listesi yok (W5a).
Birden çok belge: sekme şeridi (Tab Control, kapatma düğmesi, Ctrl+Tab), `tabs` modülü;
Window menüsü. Sürükle-bırak dosya açma (`DragAcceptFiles` / `WM_DROPFILES`).

### W1d — Bul çubuğu, sürekli kaydırma, View/Edit kipi
**Durum: bitti (54a8764)** — yönetici denetimi bekliyor: bul çubuğu (Ctrl+F, Enter, Esc), sürekli kaydırma, View/Edit (F2) ve sayfa/zoom kutuları elle denensin; zoom kutusu açılır liste değil düz kutu.
Bul çubuğu (Edit + Regex/Match case/Whole words düğmeleri, Enter = sonraki, sonuç vurgusu);
sürekli kaydırma (bütün sayfalar alt alta); View/Edit kipi düğmesi ve F2; durum çubuğunda sayfa
kutusu `1 / N` ve zoom kutusu.

### W2a — Seçim ve işaretler
**Durum: bitti (bkz. WIN-W2a commit)** — yönetici denetimi bekliyor: fareyle hover, tık, Ctrl/Shift, kutu, Alt+tık, Tab
Edit kipinde nesne üstüne gelince vurgu, tıklayınca seçim, Ctrl/Shift ile çoklu seçim, boş
alanda sürükleyerek kutu seçimi, Alt+tık alttaki nesne, Tab/Shift+Tab; `marks` ve `gesture`
modülleri kullanılır, çizim sayfa alanında.

### W2b — Taşıma ve boyutlandırma
**Durum: bitti (bkz. WIN-W2b commit)** — yönetici denetimi bekliyor: sürükle-taşı, tutamaç, Shift, ok tuşları, ekleme araçları
Seçili nesneyi sürükleyerek taşıma (hayalet görüntü), tutamaçla boyutlandırma (Shift: oran),
ok tuşları (Shift: 10 pt); çizgi/dikdörtgen/metin ekleme araçlarının sayfadaki fare kısmı.

### W2c — Pano, sağ tık menüsü, imleçler
**Durum: bitti (bkz. WIN-W2c commit)** — yönetici denetimi bekliyor: Ctrl+X/C/V, resim/metin yapıştırma, sağ tık menüsü, imleçler
Kes/kopyala/yapıştır (`sysclip`), resim yapıştırma, sağ tık menüsü (`TrackPopupMenu`, `menu`
listesinden), imleç şekilleri (taşı, boyutlandır, artı).

### W3a — Form → Win32 diyalog üreticisi (temel türler)
**Durum: bitti (bkz. WIN-W3a commit)** — yönetici denetimi bekliyor: Shortcuts, About, Password, Delete Pages, Unsaved; DPI'da ortalama
`dialogform::Form`'dan çalışma anında diyalog kuran tek üretici (kalıcı pencere, Tab sırası,
Enter = ok, Esc = iptal). Bu aşamada `Kind`: Note, Error, Group (GroupBox), Rule, Text,
Password, Choice, Check, Radio, Button, Pair. Olaylar `dialogform`'un `Event`'leriyle aynı yola.
Deneme: Help > Shortcuts, About, Password, Delete Pages, Unsaved (Save/Discard/Cancel).

### W3b — Üreticinin kalan türleri
**Durum: bitti (bkz. WIN-W3b commit)** — yönetici denetimi bekliyor: Add Text, Edit Object, Page Setup, Import Pages, New; renk, spin, önizleme sürükleme
Multiline, Color (`ChooseColorW` + hazır renkler), Picture (owner-draw, sürüklenebilir),
Steps, Progress, sayı kutusu okları (`UPDOWN_CLASS`, `Field.spin`), yan sütun (`Form.side`).
Deneme: Add Text, Edit Object, Page Setup, Import Pages (önizlemeli), New.

### W3c — Bütün diyalogların gözden geçirilmesi
**Durum: alındı (kullanıcının avaresi; prompt sohbetten verildi; avare commit etmez)**
Her menü komutunu sırayla aç; açılmayan/çöken diyalog kalmasın. `tests/actions.rs` ile
`Availability` uyumu. Bulunan eksikleri düzelt ya da "Takıldı"ya yaz.

### W4a — Print penceresi
**Durum: bitti (bkz. WIN-W4a commit)** — yönetici denetimi bekliyor: Ctrl+P elle deneme. Eksik: "Pages from" radyo noktası, bilgi ikonu, açılış odağı, Note sağ yazısı; Properties/DocumentPropertiesW denenmedi.
Print penceresi W3 üreticisiyle (yan sütunlu); yazıcı listesi, Properties (`DocumentPropertiesW`,
`winprint`'te var), sayfa aralığı, kopya, ölçek.

### W4b — Önizleme ve gerçek yazdırma
**Durum: bitti (bkz. WIN-W4b commit)** — yönetici denetimi bekliyor: Ctrl+P > Microsoft Print to PDF, ilerleme çubuğu, Cancel, önizleme düğmeleri. printcheck testi pdfium.dll yokken atlanır; vendor/pdfium.dll ile `cargo test -p pdftouch-win printcheck` çalıştırılmadı. Test için pdftouch-win dev-dependency: pdftouch-core.
Önizleme (owner-draw, adım düğmeleri), yazdırma ilerleme penceresi, "Microsoft Print to PDF"
ile gerçek yazdırma denemesi (çıktı `target\tmp\`'e).

### W5a — Settings ve tema
**Durum: bitti (bkz. WIN-W5a commit)** — yönetici denetimi bekliyor: Settings aç, Theme Dark/Light. Takıldı: menü koyu değil (bilinen sınır); ana pencere gövdesi (araç çubuğu, sayfa alanı) temaya bağlı değil; sekme yeri Win32'de uygulanmıyor (tabstrip.rs okumuyor); Picture/Color/Progress koyu değil; açılışta çerçeve rengi denenmedi.
Settings penceresi (Explorer kaydı, görüntüleyici, sekme yeri, tema). Koyu tema: pencere çerçevesi
(`DwmSetWindowAttribute`) ve denetimler; menünün koyu olmaması bilinen sınır, "Takıldı"ya yaz.

### W5b — Canlı MCP kipi ve pencere boyutu
**Durum: bitti (bkz. WIN-W5b commit)** — yönetici denetimi bekliyor: komut satırından dosya açma, boyutun saklanması, pdftouch-mcp --live ui_state. Takıldı: screenshot/mouse/key/type_text Win32'de "Unavailable" (SendInput + sayfa geometrisi gerekir); pencere konumu saklanmıyor (Store'da anahtar yok); diyalog açıkken WM_TIMER/WM_LIVE işleniyor (risk). pdftouch-win'e pdftouch-mcp bağımlılığı eklendi (L3.5, katman testi geçti); pipe için pdftouch-ui::pipe kullanıldı.
`--live` köprüsü (`live`, `pipe`; Slint'teki zamanlayıcı yerine `SetTimer` ya da
`PostMessage`), pencere boyutunun saklanması/geri yüklenmesi, komut satırından dosya açma.

### W5c — Hazırlık raporu
**Durum: boş**
Kod yazma (küçük düzeltme dışında). Slint programındaki her menü komutunun `pdftouch-w`'de
çalışıp çalışmadığını tablo olarak bu dosyaya yaz; eksikleri listele. Slint'i silmek ve
`Derle.bat`'ı değiştirmek **kullanıcı kararı**: yapma.

## 3. Ölçümler

| Ölçüm | pdftouch-app (Slint) | pdftouch-win (Win32) |
|---|---|---|
| release exe (MiB; bayt) | 27,85; 29.200.384 (2026-12-13) | 4,54; 4.764.160 (2026-12-13) |
| temiz release derleme | 12 dk 55 sn | 3 dk 32 sn |
| bir satır sonrası derleme | 3 dk 47 sn | 37 sn (bağımlılıklar ısındı) |

## 4. Takıldı

- W1d sınırları (yönetici denetimi 2026-12-13): sürekli kaydırmada sayfa render önbelleği yok (yavaş olabilir); zoom kutusu ComboBox değil düz kutu; arama vurgusu yalnızca geçerli sayfada. W1b şeridi çift tamponsuz. Kirli sekme kapatma diyaloğu W3a'ya kadar yok.

- W0b-1: `cargo check -p pdftouch-win`, `crates/pdftouch-ui/src/sysclip.rs:232`'de `clipboard-win/std` kapalı olduğu için derlenemiyor.
- Gerekli düzeltme `crates/pdftouch-ui/Cargo.toml`'da; bu dosya W0b-1'in izinli dosya listesinde değil.
  - Çözüldü (WIN-denetim): `clipboard-win` için `features = ["std"]` eklendi; `cargo check -p pdftouch-ui` temiz.
- W0b-1 UI doğrulaması: `cargo run -p pdftouch-win` penceresi açıldı ve yanıt verdi; fareyle menü gezinmesi doğrulanmadı.
- Masaüstü etkileşimi etkinleştirilmediğinden Help > About tıklaması denenemedi; aşama tamamlanmadan önce bu iki UI kontrolü yapılmalı.
  - Çözüldü (yönetici): fare denemesi avarenin işi değil (kural 13); kod 9fdceaf'te commit edildi, aşama bitti.

### W5c — Hazırlık tablosu
Kod okunarak yazıldı (2026-12-14, avare). Her Action için Win32 yolu: menü kurulumu (`pdftouch-win/src/main.rs` `build_menu`), komut yönlendirme (`main.rs` `perform_action`) ve Controller'daki kod (`pdftouch-ui/src/controller.rs` `perform`). Menü listesi `pdftouch-ui/src/menu.rs` içinde; Win32 aynı listeyi okur. "Çalışıyor" = kod yolu var; çoğunun gerçek denemesi yönetici denetimindedir.

| Action (menü yolu) | Win32'de durum | Not |
|---|---|---|
| New (File > New) | Çalışıyor | `controller.rs:751`; yeni belge |
| Open (File > Open) | Çalışıyor | `main.rs:2892`; Win32 dosya seçici doğrudan çağrılır |
| Recent Files > Clear Recent Files | Çalışıyor | `menu.rs:53`; menüde yalnızca bu komut var |
| Recent Files > son dosyalar (OpenRecent) | Yok | Win32 menüsünde dosya listesi yok; Slint `slintmenu.rs:142` listeler (E.5) |
| Close (File > Close) | Çalışıyor | Kirli belgede MessageBox sorusu (WIN-W6, `dialog.rs` ask_unsaved); elle denenmedi |
| Close All (File ve Window) | Çalışıyor | Aynı yol (WIN-W6); elle denenmedi |
| Save (File > Save) | Çalışıyor | Adsız belgede dosya seçici bağlı (WIN-W6); elle denenmedi |
| Save As (File > Save As) | Çalışıyor | `WinFileDialogs` bağlı (WIN-W6); elle denenmedi |
| Print Setup (File > Print Setup) | Çalışıyor | `controller.rs:935`; Print penceresi (W4a); yönetici denetimi bekliyor |
| Print (File > Print) | Çalışıyor | `controller.rs:936`; W4b; Microsoft Print to PDF denemesi yönetici işi |
| Settings (File > Settings) | Çalışıyor | `controller.rs:928`; W5a |
| Exit (File > Exit) | Çalışıyor | Kirli belgede soru sorulur (WIN-W6); elle denenmedi |
| Undo / Redo (Edit) | Çalışıyor | `controller.rs:779-786` |
| Cut / Copy / Paste (Edit ve Object) | Çalışıyor | `controller.rs:862-874`; pano `sysclip` |
| Delete Object (Edit ve Object) | Çalışıyor | `controller.rs:841` |
| Select All / Next Object / Previous Object / Deselect (Edit) | Çalışıyor | `controller.rs:831-840`; Emin değilim: klavye ile denenmedi |
| Find (Edit > Find) | Çalışıyor | `main.rs:2578` Ctrl+F; `findbar.rs` |
| Find Next / Find Previous (Edit) | Çalışıyor | Emin değilim: kod yolu `controller.rs:916-917`; F3 ile denenmedi |
| Select Tool (Object) | Çalışıyor | `controller.rs:893`; fare kısmı W2b |
| Add Text (Object) | Çalışıyor | `controller.rs:894`; Add Text penceresi W3b |
| Add Graphics > Add Line / Add Rectangle (Object) | Çalışıyor | `controller.rs:895-896`; fare kısmı W2b |
| Add Image > From File (Object) | Çalışıyor | Dosya seçici bağlı (WIN-W6); elle denenmedi |
| Add Image > From Clipboard (Object) | Çalışıyor | `controller.rs:858`; pano |
| Edit Object (Object) | Çalışıyor | `dialogform.rs:829`; EditObject penceresi W3b |
| Fill Color / Stroke Color (Object) | Çalışıyor | `controller.rs:880`; `dialog.rs:695` ChooseColorW |
| Set to Background / Set to Foreground (Object) | Çalışıyor | `controller.rs:875` |
| First / Previous / Next / Last Page (Document) | Çalışıyor | `controller.rs:787-790` |
| Go To Page (Document, Ctrl+G) | Kısmen | `controller.rs:791` odak ayarlıyor, Win32 okumuyor (E.6) |
| Insert Page (Document) | Çalışıyor | Sayfa penceresi `dialogform.rs:870`; dosya gerekmez |
| Delete Page (Document) | Çalışıyor | `controller.rs:806` |
| Import Pages (Document) | Çalışıyor | Dosya seçici bağlı (WIN-W6); filtre elle görülmeli |
| Export Pages (Document) | Çalışıyor | Seçici bağlı (WIN-W6); iptalde pencere açık kalır (bilinçli, Slint ile aynı) |
| Layout (Document) | Çalışıyor | `controller.rs:803` |
| Delete Pages / Rotate Pages / Move Page (Document) | Çalışıyor | `controller.rs:793-804`; sayfa penceresi |
| Duplicate Page (Document) | Çalışıyor | `controller.rs:810` |
| Rotate Right / Rotate Left (Document) | Çalışıyor | `controller.rs:814-821` |
| Edit Mode (View) | Çalışıyor | `controller.rs:904`; Emin değilim: F2 ile denenmedi |
| Zoom In / Zoom Out / Actual Size (View) | Çalışıyor | `controller.rs:822-828`; `main.rs:2488` |
| Fit Page / Fit Width (View) | Çalışıyor | `controller.rs:829-830`; `main.rs:2469` |
| Continuous Scrolling (View) | Çalışıyor | `controller.rs:923`; `main.rs:1607`; Emin değilim: fareyle denenmedi |
| Property List (View) | Çalışıyor | `controller.rs:903`; `main.rs:986` |
| Page Thumbnails (View) | Çalışıyor | `controller.rs:918`; `thumbstrip.rs:140` |
| Filter > 5 tür seçimi (Filter) | Çalışıyor | `controller.rs:897`; tür listesi `action.rs:448` |
| Filter > Make All Selectable (Filter) | Çalışıyor | `controller.rs:898` |
| Full Screen (Window) | Yok | `controller.rs:899` Effect::ToggleFullScreen; Win32 işlemiyor (E.4) |
| Next Document / Previous Document (Window) | Çalışıyor | `controller.rs:900-901`; sekmeler W1c |
| Window menüsündeki belge listesi | Çalışıyor | `tabstrip.rs:275` refresh_window_menu |
| Shortcuts (Help, F1) | Çalışıyor | `dialogform.rs:728` |
| About (Help) | Çalışıyor | `dialogform.rs:711`; W3a |
| Sağ tık menüsü ve araç çubukları | Çalışıyor | Aynı Action'lar; Emin değilim: ayrıca okunmadı |

#### Eksikler (öncelik sırasıyla)
1. **[ÇÖZÜLDÜ — WIN-W6]** **Kirli belge diyaloğu yok (E.1).** `dialogform.rs:880` Unsaved için form üretmiyor; diyalog `None` dönüyor ve gösterilmiyor. Sonuç: kirli belgede Close, Exit ve pencere X'i çalışmıyor (`main.rs:3282`, `controller.rs:1297-1307`). W3a notunda Unsaved denemesi yazılı ama kodda yok. Kod okumasına dayanıyor, çalıştırılarak doğrulanmadı.
2. **[ÇÖZÜLDÜ — WIN-W6]** **Dosya seçici bağlı değil (E.2).** `set_file_dialogs` Win32'de hiç çağrılmıyor (`controller.rs:405`). Save As, adsız Save, Import Pages, Export Pages ve Add Image From File çalışmıyor. Düzeltme: `filedialog::WinFileDialogs`'u `pdftouch-ui/src/filedialog.rs:15` trait'ine bağlayıp controller kurulumunda vermek.
3. **[ÇÖZÜLDÜ — WIN-W6; iptalde kalmak bilinçli]** **Export Pages sessiz takılıyor (E.3).** Dosya seçilmezse `pagedialog.rs:290` ve `pagedialog.rs:216` pencereyi açık bırakıyor, mesaj yok. E.2 ile birlikte çözülür.
4. **Full Screen yok (E.4).** `Effect::ToggleFullScreen` (`controller.rs:290`) Win32 tarafında hiç işlenmiyor. `main.rs` içindeki `complete_action` (`main.rs:2456-2505`) bu efekti okumuyor.
5. **Son dosyalar listesi yok (E.5).** `menu.rs:53` File > Recent Files altına yalnızca Clear Recent Files koyuyor; `OpenRecent(slot)` öğeleri Win32 menüsüne eklenmemiş.
6. **Ctrl+G sayfa kutusuna odak vermiyor (E.6).** `focus_page_box` (`controller.rs:336`, `:791`) Win32'de okunmuyor.
7. **Koyu tema eksik (E.7).** Menü ve sayfa alanı koyu değil; `Effect::ThemeChanged` Win32'de işlenmiyor (W5a notuyla aynı).
8. **Sekme yeri ayarı uygulanmıyor (E.8).** W5a notunda yazılı: `tabstrip.rs` ayarı okumuyor.

#### Emin değilim
- Find Next / Find Previous, Edit Mode, Continuous Scrolling, Select All ailesi: kod yolu var, klavye ve fare ile denenmedi.
- Sağ tık menüsü ve araç çubuğu: aynı Action'lar kullanılıyor, ayrıca okunmadı.
- Unsaved eksikliği (E.1): yalnızca kod okumasına dayanıyor.
- Print, Print Setup, Settings: pencere akışı yönetici denetiminde (W4a, W4b, W5a).
