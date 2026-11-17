# PDF Touch+ MCP — kurallar ve plan

Durum: **plan** (2026-11-17). Kod yok. Kurallar kullanıcıyla birlikte belirlendi; değişikliği kullanıcı onaylar.
Bu belge iki kitleye yazıldı: (1) sunucuyu yazacak geliştirici/ajan, (2) bölüm 2'deki **Instruction** metni
sunucunun kendini tanıtırken yapay zekaya verdiği metindir (İngilizce, olduğu gibi gönderilir).

---

## 1. Temel prensipler (tartışmaya kapalı; değişikliği kullanıcı yapar)

1. **Tek kaynak.** MCP araç listesi `Action` listesinden ve `ToolCall` enum'undan **üretilir**; elle yazılmış
   ikinci bir liste yoktur. Menü, kısayol, Help > Shortcuts ve MCP birbirinden sapamaz.
2. **Tip güvenliği (6. değişmez).** JSON yalnızca sınırda yaşar: gelen istek hemen `enum ToolCall`'a,
   giden cevap tipli `struct`'tan JSON'a çevrilir. İçeride string anahtar, `serde_json::Value` dolaşmaz.
   Sabit kümeler (`ObjectKind`, `JobState`, `ErrorCode`, `FeedbackKind`) şemada `enum` olarak yayınlanır.
3. **Asla çökme.** Her araç `Result` döner; sunucu tek bir bozuk istek ya da bozuk PDF yüzünden düşmez.
   `unwrap/expect/panic` yok. Üst sınırlar: render en fazla 4096 px kenar, toplu işte en fazla 1000 adım,
   cevap en fazla 8 MB; aşılırsa `limit_exceeded` hatası.
4. **Sessiz başarı, gürültülü hata.** Başarıda `ok: true` gibi boş onay **dönülmez**: cevap ya boştur ya da
   yalnızca yeni bilgiyi taşır (`page_version`, yeni nesne indeksi, `job` kimliği). Hata **her zaman**
   `isError: true` + tipli hata nesnesiyle döner; hata asla yutulmaz, "kısmen oldu" sessizce geçmez.
5. **Bayat referans koruması (4. değişmez).** Nesne adresi `{doc, page, page_version, index}`'tir.
   Sayfa arada değiştiyse çağrı `stale` hatası alır (cevapta güncel `page_version` vardır). Sayfa işleminden
   sonra (`epoch` arttı) bütün nesne adresleri bayattır (5. değişmez).
6. **Diyalog yok.** Programatik çağrı hiçbir zaman pencere/diyalog açmaz (mevcut kural). Gereken her değer
   argümandadır; eksikse `invalid_argument`.
7. **Açık birimler.** Nesne konumları **pt**, sayfa boyutu/yazdırma **mm**, renk `[r,g,b]` 0–1, açı derece.
   Alan adı birimi söyler: `x_pt`, `width_mm`.
8. **Determinizm.** Aynı belge + aynı çağrı = aynı cevap. Liste sıraları sabittir (nesneler PDFium
   sırasında — 1. değişmez). Rastgele kimlik yok; `job` ve `doc` kimlikleri artan sayılardır.
9. **Kayıt açık iştir.** Hiçbir araç dosyaya kendiliğinden yazmaz; yalnızca `save`/`save_as`/`export_pages`.
   `save_as` var olan dosyanın üstüne `overwrite: true` olmadan yazmaz.
10. **Dosya sınırı.** Sunucu yalnızca başlarken verilen `--root` klasörlerinde okur/yazar; dışı
    `path_outside_root`. Yol `..` ile kaçamaz (kanonik yol karşılaştırılır).
11. **Kişisel veri.** `--redact` ile metin yerine `sha256` döner (testlerdeki DHL kuralı). Feedback ve
    günlüklere belge metni yazılmaz, yalnızca hash ve yapı.
12. **Geri alınabilirlik.** Her düzenleme belgenin undo yığınına girer; `dry_run: true` işlemi yapar,
    sonucu (ve istenirse render'ı) döndürür, sonra geri alır.
13. **Toplu iş atomiktir.** `batch` adımlarından biri hata verirse öncekiler geri alınır; hata hangi adımda
    olduğunu söyler (`step`).
14. **Katman kuralı.** `pdftouch-mcp` L4 düzeyinde, Slint **bilmez**; `pdftouch-doc`, `pdftouch-pdfium`,
    `pdftouch-core`, `pdftouch-app`'in pencere-siz modüllerine (`action`, `shell`, `controller`) bağlanır.
    Crate eklemek kullanıcı kararı; katman tablosu `tests/layers.rs`'te güncellenir.

---

## 2. Instruction (sunucunun kendini tanıtması — `initialize.instructions` ve `help` aracı)

```text
PDF Touch+ MCP — edit PDF page objects (text, paths, images) and pages.

How it works
- Open a document with open_document -> you get a doc id. Everything else takes doc (and page, 1-based).
- Objects are addressed as {doc, page, page_version, index}. Get them from list_objects.
  Every edit returns the new page_version. If you send an old one you get error "stale":
  call list_objects again. Page operations (insert/delete/move/rotate) make ALL object
  addresses of that document stale.
- Units: positions pt, page sizes mm, colours [r,g,b] 0..1, angles degrees.
- Nothing is written to disk until save / save_as / export_pages.
- Success is quiet: a result is empty or only carries new data. Errors always come back
  with isError=true and {code, message, hint, retryable}. Never assume success from silence
  on an async job — check its status.
- Sync tools answer at once. Async tools (marked [async]) return {job}. Use status(job)
  or wait(job, timeout_ms). status() with no job tells you what the server is doing and
  whether it waits for something (e.g. the user in the live window).
- Look at your work: render_page / render_object return PNG. Use dry_run:true to try an edit
  and see it without keeping it. undo / redo work like the app.
- If something is broken, confusing or missing, call feedback(...). It is stored as a TODO
  for the developers. Do this instead of silently working around a problem.
```

---

## 3. Komut listesi (İngilizce; `[async]` = iş kimliği döner)

**Server / meta**
| Tool | Args | Returns |
|---|---|---|
| `help` | `topic?` | instruction text, version, capabilities, tool list |
| `status` | `job?` | no job: `{busy, jobs[], waiting_for?}`; job: `{state, progress 0..1, step, eta_ms?, error?}` |
| `wait` | `job, timeout_ms ≤ 60000` | same as `status(job)` when done or timed out (`state` tells) |
| `cancel` | `job` | — |
| `feedback` | `kind, summary, detail?, tool?, args?, error_code?` | `{id, duplicate_of?}` |
| `feedback_list` | `state?` | stored items |

**Documents**
| Tool | Args | Returns |
|---|---|---|
| `open_document` | `path, password?` | `{doc, pages, read_only_pages[]}` |
| `new_document` | `size, pages` | `{doc}` |
| `list_documents` | — | `[{doc, name, path, pages, dirty}]` |
| `document_info` | `doc` | info fields, page sizes, `epoch`, `dirty` |
| `set_info` | `doc, fields` | — |
| `close_document` | `doc, discard?` | — (error `unsaved` if dirty and not discard) |
| `save` | `doc` | — |
| `save_as` | `doc, path, overwrite?` | — |
| `undo` / `redo` | `doc` | `{page?}` changed page |

**Reading pages**
| Tool | Args | Returns |
|---|---|---|
| `list_objects` | `doc, page, kinds?, in_rect?` | `{page_version, editable, objects[{index, kind, bbox, matrix, fill, stroke, opacity, font?, text?}]}` |
| `get_object` | address | full detail |
| `find_text` | `doc, query, regex?, case?, whole_word?, pages?` | `[{page, rects[]}]` |
| `render_page` | `doc, page, scale?, max_px?, highlight?[]` | PNG image |
| `render_object` | address, `scale?` | PNG image |
| `render_pages` [async] | `doc, pages, scale` | job → PNG list |
| `screenshot` | `target: window\|dialog` (live mode only) | PNG of app window only |

**Editing objects** (all take `dry_run?`, return `{page_version, index?}`)
| Tool | Args |
|---|---|
| `edit_text` | address, `text` |
| `move_object` | address, `dx_pt, dy_pt` or `matrix` |
| `set_style` | address, `fill?, stroke?, line_width_pt?` |
| `set_opacity` | address, `alpha` |
| `delete_object` | address |
| `add_text` | `doc, page, x_pt, y_pt, text, font, size_pt, colour` |
| `add_line` / `add_rectangle` | `doc, page, rect/points, stroke, fill?, width_pt` |
| `add_image` | `doc, page, path, rect` |
| `copy_objects` | addresses → `{clip}` |
| `paste_objects` | `clip, doc, page, at?` |

**Pages** (make object addresses stale; return `{epoch}`)
| Tool | Args |
|---|---|
| `insert_pages` | `doc, at, size, count` |
| `import_pages` | `doc, at, path, pages` |
| `delete_pages` / `duplicate_page` / `move_page` / `rotate_pages` | `doc, pages…` |
| `page_setup` / `layout` | `doc, pages, setup` |
| `export_pages` [async if > 20 pages] | `doc, pages, path, overwrite?` |

**Automation**
| Tool | Args | Returns |
|---|---|---|
| `batch` [async if > 50 steps] | `doc, steps[{tool, args}], dry_run?` | per step only new data; atomic |
| `run_action` | `action` (enum of `Action`), live mode | — or error `unavailable` with reason |

---

## 4. Senkron / asenkron ve `status`

- **Senkron:** 1 s altında bitmesi beklenen her şey (okuma, tek düzenleme, tek render).
- **Asenkron:** çok sayfalı render, büyük `batch`, `export_pages`, yazdırma. Hemen `{job}` döner.
- `JobState` = `queued | running | done | failed | cancelled`. `done` sonucu, `failed` hata nesnesini taşır.
  Sonuç 10 dk ya da 32 iş tutulur, sonra `job_expired`.
- Bir belgede iş sürerken o belgeye yazan çağrı `busy` (retryable) alır; okuma serbesttir.
- `status()` (iş vermeden) `waiting_for` alanıyla neyi beklediğini söyler: `nothing | job | user`
  (canlı kipte kullanıcı açık bir diyalogdaysa). Yapay zeka böylece "neden cevap yok" sorusunu sormaz.

## 5. Hata biçimi

```json
{"isError": true, "error": {"code": "stale", "message": "page 3 changed",
  "hint": "call list_objects(doc=1,page=3)", "retryable": true, "current_page_version": 18}}
```
`ErrorCode` (enum): `invalid_argument, not_found, stale, read_only_page, unsaved, busy, path_outside_root,
file_exists, pdf_error, font_missing_glyph, limit_exceeded, unavailable, job_expired, cancelled, internal`.
`internal` = bizim hatamız: sunucu bunu **kendiliğinden** feedback'e de yazar.

## 6. Feedback → TODO

- `FeedbackKind` = `bug | wrong_result | confusing | missing_feature | slow | docs`.
- Kayıt `docs/mcp-todo.md`'ye eklenir (insan okur, git'te izlenir); her satır:
  `- [ ] #id (kind) tool — summary · error_code · 2026-11-17 · n×`.
- Aynı `kind + tool + error_code + summary` hash'i varsa yeni satır açılmaz, sayaç (`n×`) artar,
  cevapta `duplicate_of` döner.
- Belge metni ve dosya yolları yazılmaz (11. prensip); `args` içindeki yollar `root` göreli, metinler hash.
- Geliştirici satırı `[x]` yapıp commit numarasını ekler; `feedback_list` açık olanları gösterir.

---

## 7. Plan (aşamalar; her biri "bitti" kuralına uyar: Derle.bat temiz + commit + DURUM satırı)

| # | İş | Bitti ölçütü |
|---|---|---|
| M0 | Kullanıcı kararları: crate adı, JSON (`serde_json` mi elle mi), stdio | bu belgede işaretli |
| M1 | İskele: `pdftouch-mcp` crate, stdio JSON-RPC, `initialize` + `help` + `status`, hata biçimi, katman testi | MCP istemcisinden `help` cevabı |
| M2 | Salt okuma: `open/list/document_info/list_objects/get_object/find_text/render_page/render_object` | Python karşılığıyla nesne listesi `FARK YOK` |
| M3 | Düzenleme + `stale` + `dry_run` + `undo/redo/save/save_as` | her araç için test; tek noktalı yol ve sıra değişmezleri yeniden doğrulandı |
| M4 | İş kuyruğu: `[async]` araçlar, `wait/cancel`, `batch` atomik | uzun iş testinde `status` ilerleme veriyor |
| M5 | Feedback + `docs/mcp-todo.md` + `internal` hatası otomatik kayıt | tekrar eden kayıt sayaç artırıyor |
| M6 | Canlı kip: named pipe, `run_action`, `screenshot` (yalnızca uygulama penceresi) | pencerede denendi; ajan değişikliği Ctrl+Z ile geri alınıyor |
| M7 | Ölçüm: satır/süre `DURUM.md > Maliyet` | — |

### Açık sorular (kullanıcı)
- JSON: `serde_json` (kolay) mı, elle küçük çözücü (sıfır bağımlılık) mı?
- `docs/mcp-todo.md` mi, yoksa ayrı `feedback/` klasörü mü?
- Canlı kipte ajan değişikliği kullanıcının undo yığınına mı girsin, ayrı mı işaretlensin?
