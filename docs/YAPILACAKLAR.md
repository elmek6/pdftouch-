# Yapılacaklar (2026-10-02)

Bağlam ve kurallar için önce **CLAUDE.md**'yi oku. Biten işler `git log`'da ve testlerde.

## Kalan işler

1. **Sayfa işlemlerinde performans:** ekle/sil/döndür hâlâ tüm dosyayı kaydedip yeniden yükler;
   geri alma için tüm dosya baytlarını bellekte tutar (büyük dosyada her işlem dosya boyu kadar bellek).
2. **Yazı tipi listesi** ilk açılışta ~2,5 sn sürüyor (oturum boyunca önbellekte).
3. **Yazıcı:** sürücüye özel ayarlar (kalite modu, toner tasarrufu) uygulanmıyor; gerçek Canon'da denenmedi.
4. İstenirse: Foxit gibi belge sekmeleri (şu an menü çubuğunun sağında liste).
5. **Rust'a geçiş** (kullanıcı kararı, 2026-10-14): aşama aşama şartname **RUST_GECIS.md**'de.
   Önce `core/` Rust'a taşınır ve PyO3 ile Python'a açılır (Yol A), sonra `egui` ile saf Rust
   arayüz yazılır (Yol B). Python sürümü yedek olarak kalır. Ortam kurulu ve doğrulanmış.

## Bilinen sınırlar (kullanıcıya söylendi)

- Alt küme fontlarda yalnızca belgede zaten bulunan karakterler yazılabilir (`MissingGlyphs`).
- Kopyalanan nesne etiketlemeyi (marked content) ve metin kırpmasını (Tr 4-7) taşımaz.
- Pano: nesneler Windows panosuna PDFTouch biçiminde + düz metin (yalnız metinler, satır satır)
  + tek seçili görüntünün pikselleri olarak gider. Çizim/dikdörtgen için resim konmaz (kullanıcı kararı).
- PDFium'un açamadığı sayfalar boş ve salt okunur gösterilir.
