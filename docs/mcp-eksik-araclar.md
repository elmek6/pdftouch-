# MCP: eksik araçlar ve iyileştirmeler (Opus ajan için iş tanımı)

Tarih: 2026-12-19. Kaynak: canlı köprü (`pdftouch-mcp --live`) ile V0100.pdf üzerinde yapılan elle deneme
(oturumda 50 araç listelendi) ve iki ayrı yapay zekanın (Claude Code, Chrome eklentisindeki Claude) aynı
köprüyü HTTP üzerinden kullanması. Amaç: **daha az token, daha az bayt, daha az tur** ile aynı işi yapmak.

Önce oku: `AGENTS.md` → `docs/DURUM.md` → `docs/MCP.md` (özellikle bölüm 1 prensipler ve bölüm 2 Instruction).
Kurallar orada; burada tekrar edilmez. Özellikle: tip güvenliği (JSON yalnızca sınırda), sessiz başarı,
asla çökme (`unwrap` yok, üst sınırlar), araç listesi `ToolCall` enum'undan üretilir (elle ikinci liste yok),
yeni bağımlılık/crate **kullanıcı kararı**. `Derle.bat` yalnızca `--qe --hizli` ile çalışır.

## Doğrulanmış mevcut durum (2026-12-19, şemadan okundu)

| Araç | Bugünkü parametreler | Sorun |
|---|---|---|
| `render_page` | `doc, page, scale, max_px` | biçim (PNG/JPEG), kalite, `dpi`, bölge (`clip`) yok |
| `render_object` | `doc, page, page_version, index, scale` | `max_px`, biçim yok |
| `render_pages` | `doc, pages, scale` | `max_px`, biçim yok |
| `list_objects` | `doc, page, kinds, in_rect` | `limit/offset`, alan seçici yok |
| `list_form_fields` | `doc` | süzgeç ve sayfalama yok (111 alan hep birlikte gelir) |
| `find_text` | `doc, pages, query, regex, case, whole_word` | satır/bağlam yok |
| `add_image` | `doc, page, path, rect, ...` | **yalnızca dosya yolu** (`--root` altında); bayt kabul etmez |
| `export_pages` | `doc, pages, path, overwrite` | dosyaya yazar, baytı döndürmez |
| `ocr_image` | — | `Tool` enum'unda var ama canlı `tools/list`'te görünmedi; nedenini bul |

Hiçbir araç belge metnini düz/satır satır, hiçbiri gömülü görüntüyü küçültüp vermez, hiçbiri PDF baytı döndürmez.

## İşler (öncelik sırasıyla)

### M-1 · Görüntü çıktısı seçenekleri (`render_*`) · **BİTTİ** (`clip` sayfanın 4096 px'lik resminden keser; `render_object` varsayılanı 144 dpi kaldı)
- `render_page`, `render_object`, `render_pages` ortak seçenekler: `format` (`png` | `jpeg`, varsayılan `png`),
  `quality` (jpeg, 1..100), `dpi` (nokta başına; `scale` ile birlikte verilirse `invalid_argument`),
  `max_px` (hepsinde), `clip` (`{x_pt,y_pt,width_pt,height_pt}`, yalnızca `render_page`).
- **Varsayılan 100 dpi** olsun (bugün `scale` 1,5 ≈ 108 dpi; değişiklik küçük ama adı açık olsun).
- Cevapta `width_px, height_px, bytes, dpi` (metin) bulunsun; model resmi açmadan boyutu bilsin.
- Sınır: `limit_exceeded` (8 MB) korunur; aşılırsa hata ipucu "lower dpi or use jpeg" desin.

### M-2 · Gömülü görüntüler: listele ve küçülterek ver · **BİTTİ** (küçültme PDFium `render_object` ile: maske/dönüş/renk uzayı sayfadaki gibi, kod çözme tavanı 4096 px; `original` JPEG'de saklı baytı, diğerlerinde kendi piksel boyutunda PNG verir; satır içi görüntüde `encoded_bytes` yok)
- `list_images`: `{index, page, bbox_pt, pixel_width, pixel_height, colour_space, filter, encoded_bytes}`
  (örn. 15 MB'lık görüntü burada **veri çekmeden** görünür).
- `extract_image` (`doc, page, page_version, index, max_px?, dpi?, format?, quality?`): yerleşim boyutuna göre
  varsayılan **100 dpi**'ye indirgenmiş PNG/JPEG döndürür. Orijinal baytı yalnızca `original: true` ile ve boyut
  sınırı içinde verir.
- Sınırlar ve bozuk görüntü: kod çözme boyutu tavanı (piksel sayısı), hata `pdf_error`, panik yok.

### M-3 · Düz metin: `get_text` · **BİTTİ** (satır numarası istenen sayfalar boyunca sayılır, `next` = sonraki `from_line`; varsayılan 200 bin, en çok 2 milyon karakter; `estimate` de alır)
- `get_text` (`doc, pages?, from_line?, to_line?, max_chars?`): okuma sırasıyla **satırlara gruplanmış** metin;
  her satırda `page, line, text` ve istenirse `bbox_pt` (`with_boxes`).
- Büyük belge: `max_chars` aşılırsa kesilir, cevapta `next` (devam imleci) bulunur; tek çağrıda 8 MB'ı geçmez.
- `--redact` açıkken metin yerine `sha256` (MCP.md ilke 11).
- Not: satır gruplaması `pdftouch-core` yorumlayıcısının nesne sırasından yapılır; PDFium nesne sırası
  değişmezi (1. değişmez) bozulmaz.

### M-4 · Sayfalama, süzgeç, alan seçici · **BİTTİ**
- `list_objects`, `list_form_fields`, `find_text`: `limit`, `offset`; cevapta `total`.
- `list_form_fields`: `page`, `only_empty`, `only_filled`, `name_prefix`.
- `list_objects`: `fields` (hangi alanlar dönsün; örn. yalnızca `index,text`) — varsayılan bugünküyle aynı.

### M-5a · `add_image` baytla · **BİTTİ** (sınır 8 MB)
Hedef: tarayıcı eklentisindeki ajan PDF'i **tam düzenleyebilsin**: `fill_form`, `add_text` ve `add_image`
zaten HTTP'den geçer; ama `add_image` bugün yalnızca `--root` altındaki **dosya yolu** alır, eklentideki ajanın
dosya yazma yolu yoktur. Çözüm:
- `add_image` için `path` yerine `data` (base64 PNG/JPEG) seçeneği. `path` ve `data` birlikte ya da ikisi de
  yoksa `invalid_argument`. Aynı `rect`, `dry_run`, `render` davranışı.
- Sınırlar: base64 çözümden sonra en çok N MB (karar: kullanıcıya sor; öneri 8 MB), sihirli bayt denetimi
  (PNG/JPEG), kod çözme öncesi piksel sayısı tavanı, bozuk görüntü `invalid_argument`, panik yok.
- Kabul: HTTP köprüsü üzerinden (M-7 olmadan, `--live` stdin ile) base64 görüntü eklenir, `get_object` görüntü
  olarak görür, `undo` geri alır.

### M-5b · `get_pdf` · **BİTTİ** (MCP `resource` içeriği, `blob` base64, `application/pdf`; varsayılan 4 MB, `max_bytes` en çok 6.000.000; `--redact` → `unavailable`; kaydedilmemiş değişiklikler dahil)
- `get_pdf` (`doc, pages?, max_bytes?`): PDF'i base64 döndürür; sayfa alt kümesi; varsayılan üst sınır 4 MB
  (karar: kullanıcıya sor). Diske yazmadığı için onay gerektirmez ama `--redact` ile **reddedilir**.

### M-6 · Cevap boyutu bilgisi · **BİTTİ** (cevabı hesaplar ama yalnızca `{bytes, items}` yollar; `bytes` alanı 4 KB üstü veri cevaplarında)
- Büyük cevap veren araçlara `estimate: true`: işi yapmadan yaklaşık bayt ve kalem sayısı döndür.
  Model, çekmeden önce karar verebilsin. Ayrıca her büyük cevapta `bytes` alanı.

### M-7 · HTTP kapısı (`--http`) · **BİTTİ** (kararlar: `getrandom` yalnızca `pdftouch-mcp`'de; belirteç `%LOCALAPPDATA%\PDFTouch\mcp-http-token.txt`'ye, yol stderr'e; belirteç zorunlu + `--allow-origin` listesi; `--live` ile pencereye, onsuz kendi sunucusuna; ayrıntı `MCP.md` bölüm 8)
Bugünkü durum: tarayıcıdaki bir ajan pipe'a erişemez; geçici bir PowerShell köprüsüyle HTTPS sayfadan
`fetch` denendi ve çalıştı (belirteçsiz istek 403). Kalıcı sürüm:
- `pdftouch-mcp --http <port>`: `std::net::TcpListener`, **yalnızca 127.0.0.1**, tek istek tek cevap, mevcut
  `--live` köprüsünün mantığını kullanır (pipe'a aktarır). Yeni crate yok; katman değişmez (L3.5).
- Güvenlik: `X-Token` zorunlu; `Origin` ve `Host` denetimi (DNS rebinding); gövde boyutu ve okuma zaman
  aşımı tavanı; `OPTIONS` ön uçuş cevabı; belirteç loga yazılmaz; `Access-Control-Allow-Origin: *` **yok**
  (izinli kaynak listesi bayrağı).
- **Açık kararlar (kullanıcıya sor, kod yazmadan önce):**
  1. Belirteç rastgeleliği: `getrandom` bağımlılığı eklensin mi (öneri: evet), yoksa `sha2` ile türetilsin mi (zayıf).
  2. Belirteç nasıl iletilsin: başlangıçta dosyaya yazılsın mı, Help > About'ta mı gösterilsin (öneri: dosya + sohbet).
  3. Eklentiden kullanım için Origin izin listesi mi, belirteçsiz mi (öneri: belirteç şart).
- Test: pencerisiz `Server` ile gerçek TCP; yanlış belirteç 403; yanlış `Origin` 403; dev gövde 413;
  yarım istek zaman aşımı; çökme yok.

### M-8 · `ocr_image` görünürlüğü · **BİTTİ** (bilerek değildi: `ocr_image` 1a5430b'den beri `Tool::ALL`'da; canlı denemedeki 50 araçlık liste eski ikililerden geldi: `target\release\pdftouch-mcp.exe` 2026-12-09, dağıtımdaki `pdftouch.exe` 2026-12-10, OCR 2026-12-12. `--hizli`/`--ltosuz` artık `pdftouch-mcp`'yi de derler; `help` sürümü ve araç sayısını söyler)
Neden canlı `tools/list`'te yok, bilerek mi? Bilerek değilse görünür yap; bilerek ise `help`'te nedenini söyle.

## Kabul ölçütü (her iş için)
1. `pdftouch-mcp/tests/` altında yeni testler (kodla üretilen PDF; **kişisel veri/DHL yok**), `Derle.bat --qe --hizli` temiz.
2. `docs/MCP.md` komut tablosu ve gerekiyorsa Instruction metni güncel (Instruction **kısa kalsın**; en çok bir madde).
3. `docs/DURUM.md`: aşama satırı + commit + "Maliyet" satırı. Sürüm `Cargo.toml` son hane +1 (commit başına bir kez).
4. Tek iş = tek yerel commit (Türkçe mesaj). Push yok.
5. Mevcut araçların cevap biçimi geriye uyumlu kalır (yeni alanlar eklenir, eskisi silinmez).

## Sıra önerisi
M-5a → M-1 → M-4 → M-6 → M-3 → M-2 → M-5b → M-8; M-7 kullanıcı kararlarından sonra, bağımsız bir oturumda.
