# Sıkı (Qt ölçülü) diyalog biçimi

> **Tarihçe (2026-12-18):** Slint ön yüzü I8'de silindi; `main.slint` artık yok. Bu ölçüler iced
> tarafında `crates/pdftouch-iced/src/look.rs`'te izlenir (düğmeler `look::compact`). Aşağısı Slint dönemini anlatır.

PDF Touch+'ta 2026-11-17'de form diyaloglarına uygulanan ölçü düzeni (`30a9873`). Amaç: Slint
Fluent stilinin uzun, bol boşluklu kontrolleri yerine Windows/Qt (Fusion) diyaloglarının sıkı görünümü.
Başka Slint programlarına da aynen taşınabilir.

## Ölçüler (tek yerde: `global Compact`)

| Öğe | Değer |
|---|---|
| Yazı | 12 px (Segoe UI, 9 pt @ 96 dpi) |
| Metin kutusu / açılır liste yüksekliği | 23 px, 1 px kenar, iç sol boşluk 5 px |
| Düğme | 25 px yükseklik, en az 88 px genişlik (yazı + 20 px), köşe 2 px |
| Onay kutusu karesi | 13 px; radyo dairesi 14 px |
| Açılır liste satırı | 21 px |
| Radyo satırı | 22 px |
| Satırlar arası | 4 px |
| Grup kutusu iç boşluğu | yanlar 8 px, üst/alt 7 px; grup başlığı 22 px, normal ağırlık |
| Diyalog iç boşluğu | 12 px, bölümler arası 8 px, başlık 15 px |
| Etiket sütunu | 112 px |
| Varsayılan (OK) düğmesi | mavi kenar (`hover-edge`) + açık mavi zemin |

```slint
global Compact {
    out property <length> field-height: 23px;
    out property <length> button-height: 25px;
    out property <length> font-size: 12px;
}
```

## Kontroller

Fluent'in `LineEdit`, `ComboBox`, `CheckBox`, `Button`'u kendi yazı boyutunu (14 px) ve yüksekliğini
dayatır; dışarıdan küçültülemez. Bu yüzden dört küçük bileşen yazıldı (kaynak:
`crates/pdftouch-app/ui/main.slint`, `CompactEdit`, `CompactCombo`, `CompactCheck`, `CompactButton`):

- **CompactEdit:** `Rectangle` + `TextInput` (tek satır), boşken yer tutucu `Text`, odakta mavi kenar,
  `take-focus()` işlevi (`focus()` yerine).
- **CompactCombo:** kutu + `Path` ile çizilmiş ok (▾ karakteri her fontta yok), tıklayınca
  `PopupWindow` liste; `FocusScope` ile Yukarı/Aşağı, Boşluk/F4 açar.
- **CompactCheck:** 13 px kare + ✓, `TouchArea` ile `checked` değişir ve `toggled()` çağrılır.
- **CompactButton:** `primary` özelliği varsayılan düğmeyi işaretler.

Renkler programın kendi renk globalinden (`Colors.input`, `button-edge`, `hover-edge`, `text`,
`text-disabled`…) okunur; koyu tema kendiliğinden çalışır.

## Genişlikler

Diyalog genişliği Python/Qt karşılığından alınır. Qt görüntüleri %125 ölçekte alınmışsa genişlik
**÷ 1,25**. Etiket sütunu yüzünden sığmayan diyalogda biraz genişletilir (en çok ~%10).

## Dikkat

- Diyalog yüksekliği `box.preferred-height` olmalı; fazladan eklenen boşluk (`+ 32px`) Slint
  düzeninde bölümlere dağılıp başlığın altında boşluk açar.
- Kaydırma alanı içindeki alanların en küçük genişlikleri toplamı sütundan genişse yatay kaydırma
  çubuğu çıkar ve alt satır kesik görünür: sütunu ya da genişliği ayarla.
- Sonucu ölçerek doğrula: başsız çizimle PNG al, referansla piksel boyutlarını karşılaştır;
  "gözle %5" yetmez.
