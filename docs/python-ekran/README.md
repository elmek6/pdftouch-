# Python sürümü ekran görüntüleri

Bu klasördeki PNG'ler, Python/PySide6 sürümü PDFTouch'ın (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`) menülerini ve diyaloglarını gösterir. Rust arayüzüyle karşılaştırma için üretildi.

## 1. Kaynak

- Kod: `C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src`, paket `pdfedit`.
- Alım tarihi: 2026-11-14.
- Python sürümü: commit `973a365` (Python klasöründeki git deposundan okundu).

## 2. Nasıl alındı

- Betik: `C:\Users\0\AppData\Local\Temp\claude\d95c7db026b6f3fa\1293d5a3-3c10-43c7-9f9c-79d061ddaeac\scratchpad\py\grab_all.py`
- Ana pencere ve diyaloglar `show()` çağrılmadan, `QWidget.grab()` ile çizildi. Menüler de açılmadan çizildi (`aboutToShow` tetiklenerek dinamik içerik doldurulur, `adjustSize()` ile boyutlanır).
- Qt platformu: `QT_QPA_PLATFORM=windows` (betikte bu ayar var; widget'lar yine de ekrana açılmaz). İlk denemede `offscreen` kullanıldı, yazı tipleri kare kutu çıktı; bu yüzden `windows` ile yeniden alındı.
- Stil: Fusion, `QuickTipStyle`, uygulamanın `STYLE` metni, Light renk şeması, İngilizce locale. Uygulamanın `run()` fonksiyonuyla aynı.
- Ayarlar: `MainWindow`'a geçici bir INI dosyası verildi (`scratchpad\py\shots_settings.ini`). Kullanıcının kayıt defteri ayarları okunmadı ve yazılmadı.
- Örnek belge: `scratchpad\py\a.pdf`, tek sayfa, Helvetica metni. Kişisel veri içermez.
- Fare, klavye, PowerShell ve ekran yakalama kullanılmadı.


## 3. Klasör düzeni ve dosya adları

- `view/`: uygulama açıldığı andaki durum (View modu). `main_window.png`, `menubar.png` ve menüler.
- `edit/`: Edit modu. Ana pencere, menüler, sağ tık ve sekme listesi menüleri, diyaloglar, mesaj kutuları.
- `menu_<Menü>.png`: üst menüler (`menu_File.png`, `menu_View.png` gibi).
- `menu_<Menü>_<AltMenü>.png`: alt menüler (`menu_File_RecentFiles.png`, `menu_View_Toolbars.png`, `menu_Object_AddGraphics.png`).
- `menu_PageContext*.png`: sayfanın sağ tık menüsü.
- `menu_DocumentList.png`: sekme listesinin sağ tık menüsü.
- `dialog_<Ad>.png`: diyaloglar.
- `msg_<Ad>.png`: mesaj kutuları.

## 4. Bilinen eksikler ve farklar

- Dosya ve renk diyalogları Windows'un kendi pencereleri. Bunlar yakalanamadı; Qt'nin kendi sürümleri çizildi (`dialog_File*.png`, `dialog_*Color.png`). Görünüm Windows'takinden farklı.
- `QPageSetupDialog` (yazdırma içindeki native sayfa ayarı) yakalanamadı.
- Hata ve uyarı kutularından yalnızca `msg_DeleteOnlyPage.png` üretildi.
- Statik `QMessageBox`, `QInputDialog` ve `QColorDialog` çağrıları `exec()` yaptığı için, içerikleri aynı parametrelerle elle kurularak çizildi. `dialog_About.png` ikonu küçük bir farkla görünebilir.
- `dialog_NewDocument.png`, pano görseli olmadan çizildi (pano içeriği yakalanmasın diye).
- Yazdırma diyaloğunda yazıcı adları görünür.

## 5. Yeniden üretme

```
cd "C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src"
set PYTHONDONTWRITEBYTECODE=1
"C:\Users\0\AppData\Local\Python\bin\python.exe" "C:\Users\0\AppData\Local\Temp\claude\d95c7db026b6f3fa\1293d5a3-3c10-43c7-9f9c-79d061ddaeac\scratchpad\py\grab_all.py"
```

Betik çıktıyı `scratchpad\py\shots\view` ve `scratchpad\py\shots\edit` klasörlerine yazar. Bu klasörlere kopyalamak elle yapılır.

## 6. Amaç

Rust arayüzünü bu görüntülerle karşılaştırmak. Hedef fark en çok %5; ayrıntı `docs\DURUM.md > Sıradaki adımlar` bölümünde.

Durum (2026-11-14): `windows` platformuyla yeniden alındı, yazılar okunuyor. 60 PNG (14 `view`, 46 `edit`); `dialog_About.png` dahil.
