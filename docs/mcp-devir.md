# MCP devir notu (2026-12-20)

Yeni oturum için: önce `AGENTS.md`, `docs/DURUM.md`, `docs/MCP.md` (bölüm 1-2, komut tablosu, bölüm 8),
`docs/mcp-eksik-araclar.md`. Bu dosya yalnızca son oturumun özeti ve açık kalanlardır.

## Yapılanlar (hepsi `iced` dalında, yerel commit, push yok)

| İş | Commit | Özet |
|---|---|---|
| M-5a | `a7db157` | `add_image` base64 `data` (en çok 8 MB) |
| Pencere | `4cdb972` | pencere kapanınca süreç biter; kapatma düğmesi kaydedilmemiş belgeyi sorar |
| M-1 | `711ada3` | `render_*`: `dpi` (varsayılan 100), png/jpeg, `quality`, `max_px`, `clip` |
| M-4 | `cc8b99d` | listelerde `offset/limit/total`, form süzgeçleri, `list_objects fields` |
| M-6 | `67d9de5` | 6 araçta `estimate: true` → `{bytes, items}`; 4 KB üstü cevaplarda `bytes` |
| M-3 | `5771798` | `get_text` (satır satır, `from_line/to_line`, `max_chars` + `next`, `with_boxes`, redact → hash) |
| M-2 | `0d92608` | `list_images`, `extract_image` (100 dpi; `original`: saklı JPEG ya da yerel boyutta PNG) |
| M-5b | `513a88f` | `get_pdf` (base64 PDF, sayfa alt kümesi, 4 MB varsayılan, `--redact` ile `unavailable`) |
| M-8 | `4ec15ae` | `ocr_image` eksikliği eski exe'lerdendi; `Derle.bat --hizli/--ltosuz` `pdftouch-mcp`'yi de derler; `help` sürüm + araç sayısı |
| M-7 | `bab64e2` | `--http <port>` kapısı: 127.0.0.1, `X-Token` zorunlu, Host/Origin denetimi, ön uçuş, sınırlar; `getrandom` (kullanıcı kararı) |

Sürüm 0.1.11. Son `Derle.bat --qe --hizli`: temiz, 378 sn, 882 test (2026-12-20).

## Açık kalanlar

1. **HTTP kapısı gerçek tarayıcıdan denenmedi** (yalnızca `tests/http.rs` gerçek TCP). Chrome eklentisinden
   deneme: `pdftouch-mcp.exe --live --http 8765 --allow-origin https://claude.ai`; belirteç
   `%LOCALAPPDATA%\PDFTouch\mcp-http-token.txt`; `POST http://127.0.0.1:8765/mcp`, başlık `X-Token`.
   Eklenti istekleri `chrome-extension://…` kaynağından geliyorsa o da `--allow-origin` ile eklenmeli
   (gerçek Origin değeri denemede görülüp MCP.md'ye yazılmalı).
2. **[YAPILDI 0.1.12: açık hata mesajı; çok istemcili pencere büyük planda]** **Boru çakışması:** `--http --live` ile stdio `--live` köprüsü aynı anda çalışırsa biri boruya bağlanamayabilir
   (`unavailable`). İstenirse pencere tarafında çok örnekli boru ya da açık hata mesajı.
3. **[YAPILDI 0.1.12: Derle.bat dağıtıma pdftouch-mcp.exe ekler; tam derleme kullanıcı kararıyla (3)]** **Dağıtılan exe'ler eski:** `target\release\pdftouch-mcp.exe` (2026-12-09) ve `target\dist\PDFTouch\pdftouch.exe`
   (2026-12-10). Yeni araçlar için tam derleme (Derle seçenek 3) gerekir; kullanıcıya hangi seçenek sorulur.
   Tam derleme de `pdftouch-mcp.exe`'yi dağıtım klasörüne kopyalamıyor (istenirse eklenir).
4. **Elle denenecekler (kullanıcı, pencerede):** kaydedilmemiş belgeyle kapatma düğmesi Unsaved soruyor mu;
   pencere kapanınca `pdftouch.exe` süreci bitiyor mu (ajan WM_CLOSE ile boş pencereyi kapattı, süreç bitti;
   düğme + kaydedilmemiş belge denenmedi). Ayrıca `MCP.md` bölüm 9'daki işaretsiz maddeler.
5. **[Büyük plana yazıldı, çalışır haliyle kaldı]** `get_text` satır gruplaması basit (aynı taban çizgisinde art arda gelen parçalar); çok sütunlu sayfada sütunlar
   karışabilir. Gerçek belgede bakılmadı.
6. **[Büyük plana yazıldı]** `extract_image` küçültmesi PDFium `render_object` ile (görüntü sayfadaki gibi, kırpılmış kutu biraz geniş);
   satır içi görüntülerde `encoded_bytes` yok.
7. **[Büyük plana yazıldı]** iced dönemi eksikleri (DURUM > Sıradaki adımlar): `livewindow.rs` ve `screens.rs` iced `headless.rs` ile yeniden yazılacak.

## Kurallar (hatırlatma)
Ajan açma yok, tek oturum. Ara adımda yalnızca `cargo clippy -p pdftouch-mcp --all-targets -- -D warnings` ve
`cargo test -p pdftouch-mcp`; sonda bir kez `cmd //c ".\Derle.bat --qe --hizli < nul"`. Her iş ayrı commit,
sürüm +1, MCP.md/DURUM güncel. Ekran görüntüsü/fare/klavye yalnızca kullanıcı izniyle ve "windows cerrah" skill'iyle.
