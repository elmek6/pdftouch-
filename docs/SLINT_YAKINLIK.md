# Slint ↔ Python yakınlığı — yan dal planı (`slint-yakinlik`)

Amaç: `pdftouch-slint` (Slint kabuğu) **görünüm ve işlev** olarak Python/PySide6 sürümüne
(`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\pdfedit\ui`) çok yakın olsun. **Ölçüt = Python.**
Python klasörü yalnızca **okunur**.

## Çalışma düzeni (öteki ajanla çakışmayı önleme)

- Ayrı worktree: `C:\DEPO-1\FIXED\pl\Rust\PDFTouch-yakinlik`, dal `slint-yakinlik`
  (`slint-gecis`'in `2abf8e4` commit'inden ayrıldı). Ana klasöre ve `slint-gecis` dalına **dokunulmaz**.
- **Öteki ajanın alanı (dokunma):** sürekli kaydırma (`strip.rs`, sayfa görünümü/Flickable),
  Slint mantığı (S3 kalanları, S4 paneller, S5 diyaloglar), `gesture.rs`, `panelstate.rs`, `controller.rs`.
- **Bu dalın alanı:** yalnızca görünüm ve düzen: renk/boşluk/boyut/yazı tipi, menü ve araç çubuğu
  görünümü, sekme şeridi biçimi, durum çubuğu, sağ tık menüsü biçimi, ikon tonlama.
  Mantık değişikliği gerekiyorsa **yapma, bu dosyanın "Öteki ajana notlar" bölümüne yaz.**
- En çok çakışacak dosyalar: `ui/main.slint`, `src/slintapp.rs`. Bu yüzden **küçük, sık commit**;
  her commit tek bir görsel kalem. Birleştirme: `git rebase slint-gecis` (çakışmayı yalnız bu dal çözer).
- Önce `Durum: alındı` commit'i, bitince `Durum: bitti (<commit>)` (avare.md kuralı).
- Her commit öncesi `Derle.bat` (fmt + clippy `-D warnings` + test + katman testi) temiz.
- Yeni `.rs` dosyası, yeni crate, `Action` listesi değişikliği: **yok** (menü/araç verisi tek kaynak kalır).

## Nasıl yapılır (her kalem için aynı döngü)

1. Python'daki karşılığı oku (`main_window.py`, `titlebar.py`, `STYLE` bloğu satır ~2201-2250).
2. Slint'te değeri `Colors` global'ine veya ilgili bileşene taşı (sihirli sayı bırakma;
   renkler `Colors` içinde, Python adlarıyla not düş).
3. Uygulamayı aç, **yalnızca uygulama penceresinin** görüntüsünü al, Python penceresiyle
   yan yana karşılaştır. Python'un gerçek PDF'i yerine kodla üretilmiş örnek PDF kullan.
4. Sapma bırakılıyorsa (Slint kısıtı) aşağıdaki "Bilinen sapmalar"a yaz.

## Kalemler ve Python ölçütü

| # | Kalem | Python ölçütü | Slint'te bakılacak | Durum |
|---|---|---|---|---|
| Y1 | Renk paleti (açık tema) | pencere `#f0f0f0`, sayfa alanı `#a0a0a0`, ayraç `#c8c8c8`/`#d4d4d4`, vurgu `#3399ff`, hover `#e5f1fb`, basılı/işaretli `#cce4f7` | `Colors` global | bitti (palet zaten Python değerleri; tab/liste renkleri Y2/Y9) |
| Y2 | Başlık/sekme şeridi | şerit `#dde3ea` alt çizgi `#c4ccd6`; sekme `#cdd5de` kenar `#b9c2cd`, dolgu 5/8 px, min 90 max 220 px, seçili `#f0f0f0` + üst 2 px `#3399ff`, hover `#e5f1fb` | `TabCell`, `tab_strip` | bitti (elle görüldü) |
| Y3 | Pencere düğmeleri (küçült/büyüt/kapat) | şeffaf, hover `#c3ccd7`, kapat hover `#e81123` beyaz yazı | başlık çubuğu | bitti (çerçevesiz pencere, kendi başlık çubuğu; küçült/büyüt/kapat, sürükle, çift tık, kenardan boyut; elle denendi) |
| Y4 | Menü çubuğu | `#f0f0f0`, Foxit sırası, `&` kısayol alt çizgisi | `slintmenu.rs`, menü bileşeni | bitti (yerel menü yerine kendi menü çubuğu, #f0f0f0; Alt+harf kısayolu yok) |
| Y5 | Araç çubukları | iki satır, 24 px ikon, çubuk altı 1 px `#d4d4d4`, aralık 1 px, iç boşluk 2 px, ayırıcı 1 px `#c8c8c8` kenar 4 px | `ToolRow`, `ToolSeparator` | boş |
| Y6 | Araç düğmesi durumları | normal: kenar şeffaf, yarıçap 2; hover `#e5f1fb`+`#3399ff` kenar; basılı/işaretli `#cce4f7`+`#3399ff` | `ToolButton` | bitti (zaten Python gibi; elle görüldü) |
| Y7 | Aç-kapa menülü düğme | sağda 11 px ok alanı, hover'da sol çizgi | `ToolItem` menülü | boş |
| Y8 | View/Edit kip düğmesi | kalın yazı; View yeşil `#2e9e4f` beyaz yazı; Edit turuncu `#f5a300` siyah yazı; hover kenar `#3399ff` | araç çubuğu başı | bitti (elle görüldü) |
| Y9 | Sol belge listesi / panel zemini | `#e9edf2`, sağ çizgi `#c4ccd6`, öğe 6 px, seçili beyaz + sol 3 px `#3399ff` | panel kabuğu (S4 ile çakışabilir → yalnızca renk) | bitti (yalnız renk, dikey liste zemini) |
| Y10 | Durum çubuğu | `#f0f0f0`, üst çizgi `#d4d4d4`, öğeler kenarsız | `status_bar`, `BarButton` | bitti (ikonlu sayfa okları, 12 px yazı; sayfa kutusu/zoom kutusu biçimi Python gibi değil: Slint LineEdit) |
| Y11 | Bul çubuğu | `#f7f3d8`, üst çizgi `#d6cf9c` | yok (Slint'te bul çubuğu S4+) → yalnızca not | not |
| Y12 | Ağaç/tablo (özellik listesi) | beyaz, dönüşümlü `#f6f6f6`, seçili `#cce4f7`, başlık `#ececec` | S4 | ertelendi |
| Y13 | Yazı tipi ve boyutu | Fusion/Windows varsayılanı (Segoe UI 9 pt); Slint'te aynı aile ve boyut | `MainWindow` default-font | bitti (Segoe UI, 12 px) |
| Y14 | Sağ tık menüsü | Python `Add Graphics`/`Add Image` alt menüleri, sıra ve ikonlar | üretilmiş menü bloğu | bitti (sıra Python gibi: Properties satırı eklendi, Edit Object pano grubundan sonra; menu.rs ortak liste, egui da aynı) |
| Y15 | İpuçları | Python'un `QuickTipStyle` (hızlı ipucu) gecikmesi ve biçimi | `HoverTip` | bitti (150 ms) |

Y9/Y12 öteki ajanın S4 işiyle aynı dosyalara değeceği için: **yalnızca renk sabitleri**, düzen yok.

## Bilinen sapmalar (Slint kısıtı)

- Pencere çerçevesiz (`no-frame`), başlık ve menü çubuğu Slint'te çizilir: Python'daki gibi. Eksikler: Alt+harf ile menü açma, başlıkta program ikonu, sağ tık/ikon sistem menüsü (Restore/Move/Size). Windows'un kenara yapıştırması (snap) denenmedi.
- Kesikli seçim çizgisi yok (`Rectangle` kesik kenar bilmez) — zaten `SLINT_GECIS.md`'de var.

## Öteki ajana notlar (mantık gerektiren, bu dalın yapmadığı şeyler)

- Araç çubuğundaki Find kutusu (Python: araç çubuğunda 180 px kutu, `Find…`) Slint'te sağda; yerini değiştirmek düzen+mantık, öteki ajana not.
- Sayfa açılışta Python'da genişliğe sığdırılmış, Slint'te küçük: kaydırma/sığdırma mantığı öteki ajanın işi.
(Boş. Görsel iş sırasında mantık değişikliği gerektiren bir şey çıkarsa buraya yazılır.)

## Bitti sayılma

Tüm Y kalemleri `bitti` veya "Bilinen sapmalar"da; Python ve Slint pencereleri yan yana
karşılaştırıldı; `Derle.bat` temiz; `slint-gecis`'e rebase sorunsuz.
