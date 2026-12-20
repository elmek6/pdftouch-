# PDF Touch+ MCP — kurallar ve plan

Durum: **M1–M6 bitti** (2026-11-17): `crates/pdftouch-mcp` iskeleti, salt okuma, düzenleme araçları, iş kuyruğu ve `batch`. Kurallar kullanıcıyla birlikte belirlendi; değişikliği kullanıcı onaylar.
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
6. **Diyalog yok — tek istisna kullanıcı onayı.** Gereken her değer argümandadır (eksikse
   `invalid_argument`); dosya seçme vb. diyaloğu açılmaz. **İstisna:** diske yazan ya da silen işlemler
   kullanıcıya onay sorar (bkz. 9). Onay beklenirken iş `[async]` olur, `status().waiting_for = user`;
   kullanıcı reddederse hata `denied_by_user`.
7. **Açık birimler.** Nesne konumları **pt**, sayfa boyutu/yazdırma **mm**, renk `[r,g,b]` 0–1, açı derece.
   Alan adı birimi söyler: `x_pt`, `width_mm`.
8. **Determinizm.** Aynı belge + aynı çağrı = aynı cevap. Liste sıraları sabittir (nesneler PDFium
   sırasında — 1. değişmez). Rastgele kimlik yok; `job` ve `doc` kimlikleri artan sayılardır.
9. **Diske yazmak kullanıcı onayı ister.** Hiçbir araç dosyaya kendiliğinden yazmaz; yalnızca
   `save`/`save_as`/`export_pages`, ve bunlar **kullanıcı onay verdikten sonra** yazar (canlı kipte pencerede
   onay kutusu; başsız kipte MCP istemcisinin araç onayı + `--allow-write` bayrağı olmadan reddedilir).
   Dosya silme / üzerine yazma **her zaman** onay diyaloğu ister; `overwrite: true` tek başına yetmez.
10. **Dosya sınırı (izinli klasörler).** Sunucu yalnızca başlarken verilen `--root` klasörlerinde okur/yazar; dışı
    `path_outside_root`. Yol `..` ile kaçamaz (kanonik yol karşılaştırılır).
11. **Kişisel veri.** `--redact` ile metin yerine `sha256` döner (testlerdeki DHL kuralı). Feedback ve
    günlüklere belge metni yazılmaz, yalnızca hash ve yapı.
12. **Ortak geri alma.** Kullanıcı ve yapay zeka **aynı** undo yığınını kullanır, birlikte çalışır: ikisi de
    herhangi bir adımı geri alabilir. Her adım yazarıyla işaretlenir (`by: user|ai`), `history` aracı ve
    pencere bunu gösterir. Kullanıcı arada değiştirdiyse yapay zekanın adresi `stale` olur (5. prensip). `dry_run: true` işlemi yapar,
    sonucu (ve istenirse render'ı) döndürür, sonra geri alır.
13. **Toplu iş hep ya da hiç.** `batch` = tek çağrıda birden çok adım. Biri hata verirse öncekiler de geri
    alınır, belge yarım kalmaz; hata hangi adımda olduğunu söyler (`step`). Başarılı `batch` undo'da tek adımdır.
14. **Katman kuralı.** `pdftouch-mcp` L3.5 düzeyinde (M6a'dan beri), pencere kütüphanesi **bilmez**; `pdftouch-doc`,
    `pdftouch-pdfium`, `pdftouch-pdf`, `pdftouch-core`'a bağlanır. `pdftouch-iced` (L4, eskiden Slint'li `pdftouch-app`) ona bağlanır ve canlı
    kipte aynı sunucuyu pencerenin içinde çalıştırır. Crate eklemek kullanıcı kararı; katman tablosu
    `tests/layers.rs`'te güncellenir.

---

## 2. Instruction (kısa tanıtım) ve ayrıntı katmanları

Üç katman, tekrar yok:
1. **`initialize.instructions`** — aşağıdaki kısa metin (genel tanım + temel kurallar).
2. **`help(topic?)`** — ayrıntı: adresleme, stale, async, hata kodları, örnek akışlar.
3. **Her aracın `description` + JSON şeması** — o aracın argümanları/birimleri; `Action` listesinden üretilir.

```text
PDF Touch+ MCP: view and edit objects (text, paths, images) and pages of PDF files,
alone or together with the user in the open PDF Touch+ window.
- open_document -> doc id. Objects: {doc, page, page_version, index} from list_objects.
  Old page_version -> error "stale": list again.
- Success is quiet; errors always come back with a code and a hint.
- Long or user-approved work is async: returns {job}; use status / wait.
- Saving or deleting files asks the user first.
- Look at results with render_page / screenshot. Report problems with feedback.
- Editing a PDF: list_form_fields first; fields exist -> tell the user, default to fill_form.
  add_text only if no field fits.
- More: help(topic).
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
| `list_form_fields` | `doc, page?, only_empty?, only_filled?, name_prefix?, offset?, limit?` | `{total, fields[{name, kind, value, options, read_only, max_len?, multiline, page?, rect?}]}` (AcroForm; boş liste = formsuz dosya) |
| `fill_form` | `doc, values` | `{epoch}`; `values`: alan adı → metin / `true`/`false` (onay kutusu) / metin dizisi (çok seçimli liste kutusu, `list_form_fields > multi_select`); hepsi ya da hiçbiri, tek geri alma adımı, batch adımı olabilir |
| `close_document` | `doc, discard?` | — (error `unsaved` if dirty and not discard) |
| `save` | `doc` | — |
| `save_as` | `doc, path, overwrite?` | — |
| `undo` / `redo` | `doc` | `{page?}` changed page |

**Reading pages**
| Tool | Args | Returns |
|---|---|---|
| `list_objects` | `doc, page, kinds?, in_rect?, fields?[], offset?, limit?` | `{page_version, editable, total, objects[{index, kind, bbox, matrix, fill, stroke, opacity, font?, text?}]}` |
| `get_object` | address | full detail |
| `find_text` | `doc, query, regex?, case?, whole_word?, pages?, offset?, limit?` | `{total, hits[{page, rects[]}]}` |
| `get_text` | `doc, pages?, from_line?, to_line?, max_chars?` (200000; ≤ 2000000), `with_boxes?` | `{lines[{page, line, text \| text_sha256, cut?, bbox_pt?}], next?, unread_pages?}`: aynı taban çizgisinde art arda gelen metin parçaları bir satır (yorumlayıcı sırası) |
| `list_images` | `doc, pages?, offset?, limit?` | `{total, images[{page, page_version, index, bbox_pt?, pixel_width, pixel_height, colour_space, bits_per_component, filter, encoded_bytes?, inline?}]}` (veri çekmeden) |
| `extract_image` | address, `dpi?` (gösterilen boyuta göre, 100), `max_px?, format?, quality?, original?` | PNG/JPEG; `original`: saklı JPEG baytı ya da kendi piksel boyutunda PNG |
| `render_page` | `doc, page, dpi?` (varsayılan 100) veya `scale?`, `max_px?, format? (png/jpeg), quality?, clip?`, `highlight?[]` | PNG/JPEG + `width_px, height_px, bytes, dpi` |
| `render_object` | address, `dpi?`/`scale?, max_px?, format?, quality?` | PNG/JPEG |
| `render_pages` [async] | `doc, pages, dpi?`/`scale?, max_px?, format?, quality?` | job → resim listesi |
| `screenshot` | `target: window\|dialog\|page_area` (live mode) | PNG, **only the app window** (never full screen) |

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
| `add_image` | `doc, page, path` veya `data`, `rect` (`data`: base64 PNG/JPEG, en çok 8 MB; ikisinden tam biri) |
| `ocr_image` | address (an image), `invisible?, font?` — reads the image with Windows OCR, writes one text object per line where the pixels are; one undo step |
| `copy_objects` | addresses → `{clip}` |
| `paste_objects` | `clip, doc, page, at?` |

**Pages** (make object addresses stale; return `{epoch}`)
| Tool | Args |
|---|---|
| `insert_pages` | `doc, at, size, count` |
| `import_pages` | `doc, at, path, pages` |
| `delete_pages` / `duplicate_page` / `move_page` / `rotate_pages` | `doc, pages…` |
| `page_setup` / `layout` | `doc, pages, setup` |
| `get_pdf` | `doc, pages?, max_bytes?` (4 MB; ≤ 6000000) | PDF, MCP `resource` (`blob` base64, `application/pdf`) + `{pages, bytes}`; diske yazmaz, onay istemez; `--redact` ile `unavailable` |
| `export_pages` [async if > 20 pages] | `doc, pages, path, overwrite?` |

**Automation**
| Tool | Args | Returns |
|---|---|---|
| `batch` [async if > 50 steps] | `doc, steps[{tool, args}], dry_run?` | per step only new data; atomic |
| `run_action` | `action` (enum of `Action`), live mode | — or error `unavailable` with reason |
| `history` | `doc` | undo stack `[{step, by: user\|ai, label}]` |

**Virtual input (live mode, for detailed UI use; only inside the app window)**
| Tool | Args | Returns |
|---|---|---|
| `mouse` | `action: move\|click\|double\|right\|drag, at, to?, coords: window_px\|page_pt` | — |
| `key` | `keys` (enum `Key` + modifiers, e.g. Ctrl+Z) | — |
| `type_text` | `text` (into the focused field) | — |
| `ui_state` | — | open window/dialog, focused field, selection, tool, zoom |

Sanal girdi gerçek fare/klavyeyi taşımaz; olayı doğrudan uygulamanın penceresine verir (kullanıcının
imleci oynamaz). Her girdiden sonra `screenshot` ile sonuç görülebilir.

---

**Cevap boyutu (M-6):** `list_objects`, `get_object`, `find_text`, `get_text`, `list_images`, `extract_image`, `get_pdf`, `list_form_fields`, `render_page`, `render_object`
`estimate: true` alır: cevap yerine `{bytes, items}` (resimde `width_px, height_px` da; `bytes` gönderilecek
haliyle, resimde base64). 4 KB'lık ve daha büyük veri cevapları ayrıca `bytes` alanı taşır.

## 4. Senkron / asenkron ve `status`

- **Senkron:** 1 s altında bitmesi beklenen her şey (okuma, tek düzenleme, tek render).
- **Asenkron:** çok sayfalı render, büyük `batch`, `export_pages`, yazdırma. Hemen `{job}` döner.
- `JobState` = `queued | running | done | failed | cancelled`. `done` sonucu, `failed` hata nesnesini taşır.
  Sonuç 10 dk ya da 32 iş tutulur, sonra `job_expired`.
- Bir belgede iş sürerken o belgeye yazan çağrı `busy` (retryable) alır; okuma serbesttir.
- **İş parçacığı modeli (M4 kararı):** belge PDFium tutamaçları ve `Rc` taşıdığı için `Send` değil; işler
  ayrı iş parçacığında değil, sunucunun kendi iş parçacığında **adım adım** (bir sayfa / bir batch adımı)
  ilerler: stdin ayrı bir iş parçacığında yalnızca satırları taşır, ana döngü girdi yokken adım atar,
  `wait` ise döngüde bekletilir (park) ve iş bitince/süre dolunca cevaplanır; `status` hep hemen döner.
- `batch` adımlarında `doc` yazılmaz; nesne adresi batch **öncesindeki** `page_version`'ı kullanır (batch
  sayfa işlemi gelene kadar onu güncel sürüme çevirir), indeksler önceki adımlardan sonraki hâle göredir.
- `status()` (iş vermeden) `waiting_for` alanıyla neyi beklediğini söyler: `nothing | job | user`
  (canlı kipte kullanıcı açık bir diyalogdaysa). Yapay zeka böylece "neden cevap yok" sorusunu sormaz.

## 5. Hata biçimi

```json
{"isError": true, "error": {"code": "stale", "message": "page 3 changed",
  "hint": "call list_objects(doc=1,page=3)", "retryable": true, "current_page_version": 18}}
```
`ErrorCode` (enum): `invalid_argument, denied_by_user, not_found, stale, read_only_page, unsaved, busy, path_outside_root,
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
- Kayıt dosyası sunucu bayrağıyla verilir: `--feedback <dosya>` (geliştiricinin yapılandırması: `--root` kuralına tabi değil, `--allow-write` gerekmez; yalnızca o dosyaya ekleme yapar). Verilmezse kayıtlar bellekte kalır, cevap `hint` ile "kalıcı değil" der (hata değil). Dosya başlıkla oluşturulur; açılışta okunup id sayacı ve tekrar tablosu kurulur (`[x]` satırlar kapalı, bozuk satırlar yok sayılır).
- Her `internal` hata (araç, iş adımı, panik) `kind=bug`, `error_code=internal` ile kendiliğinden yazılır (aynı tekrar kuralı).
- Sınırlar: `summary` ≤ 200, `detail` ≤ 4000 karakter (aşarsa `invalid_argument`); `feedback_list(state?: open|closed|all)` -> `{items:[...]}`.

---

## 7. Plan (aşamalar; her biri "bitti" kuralına uyar: Derle.bat temiz + commit + DURUM satırı)

| # | İş | Bitti ölçütü |
|---|---|---|
| M0 | Kullanıcı kararları: crate adı, JSON (`serde_json` mi elle mi), stdio | bu belgede işaretli |
| M1 | İskele: `pdftouch-mcp` crate, stdio JSON-RPC, `initialize` + `help` + `status`, hata biçimi, katman testi | MCP istemcisinden `help` cevabı |
| M2 | Salt okuma: `open/list/document_info/list_objects/get_object/find_text/render_page/render_object` | bitti (18f8d9c): nesne sırası yorumlayıcıyla aynı (test); Python karşılaştırması M3'te |
| M3 | Düzenleme + `stale` + `dry_run` + `undo/redo/save/save_as` | bitti (65df009): her araç için test (`tests/edit.rs`); tek noktalı yol ve sıra değişmezleri yeniden doğrulandı; `--allow-write` yoksa `denied_by_user` |
| M4 | İş kuyruğu: `[async]` araçlar, `wait/cancel`, `batch` atomik | bitti (2ce92a2): `tests/jobs.rs`; `status` ilerleme/eta veriyor, batch tek undo adımı |
| M5 | Feedback + `docs/mcp-todo.md` + `internal` hatası otomatik kayıt | bitti (28c30f6): `tests/feedback.rs` + `src/feedback.rs` birim testleri; tekrar eden kayıt dosyada yerinde sayaç artırıyor |
| M6 | Canlı kip: named pipe, `run_action`, `screenshot`, sanal fare/klavye, `ui_state`, onay diyaloğu, ortak undo (`by`) | bitti (M6a aa81488, M6b c357207): M6a pipe, `--live` köprüsü, `run_action`, onay, ortak undo (`tests/live.rs`); M6b `screenshot`, `mouse`/`key`/`type_text`, `ui_state` (`tests/livewindow.rs`) |
| M7 | Ölçüm: satır/süre `DURUM.md > Maliyet` | bitti (2026-11-18): Maliyet satırı, bölüm 8–9 |

### Canlı kip mimarisi (M6a)

> **2026-12-18 (I8):** Slint ön yüzü (`pdftouch-app`, `slintapp.rs`) silindi. Aşağıdaki M6a/M6b anlatısı
> Slint dönemini anlatır; bugün pencere `pdftouch-iced`: boru olayları iced `Subscription`'ı (`src/live.rs`),
> ekran resmi iced `window::screenshot`, `dialog`/`page_area` kırpması container kimliğiyle, sanal olaylar iced
> mesajı olarak oynatılır. Mantık (`live.rs`, `pipe.rs`, `LiveDocs`) `pdftouch-ui`'de.

`pdftouch-mcp.exe --live` yalnızca köprüdür: stdin satırlarını `\\.\pipe\pdftouch-<kullanıcı adının sha256'sı>-in`
borusuna yazar, `-out` borusundan geleni stdout'a (iki boru: senkron boru tutamacı aynı anda okuyup yazamaz).
Pencere yoksa köprü `initialize`/`tools/list`/`help`/`status`'u kendi cevaplar, diğer her araç `unavailable`
("open PDF Touch+"). Pencere (`pdftouch-app`: `pipe.rs` iş parçacığı, `live.rs` pencerisiz, `slintapp.rs`
`invoke_from_event_loop`) **aynı `Server`'ı** çalıştırır: araçlar belgeleri bir `DocStore` trait'inden alır
(başsızda `OwnedDocs`); canlı kipte pencere her çağrı için açık sekmelerini `LiveDocs` olarak ödünç verir ve
geri alır (kopya yok; araç açtığı belge yeni sekme, kapattığı sekme gider; değişen belgenin seçimi düşer,
sayfa önbelleği `page_version` ile yenilenir). Boruların güvenlik tanımı `D:P(A;;GA;;;OW)(A;;GA;;;SY)`
(yalnızca sahibi = pencereyi açan kullanıcı ve sistem; varsayılan DACL herkese okuma verirdi),
`PIPE_REJECT_REMOTE_CLIENTS`, `FILE_FLAG_FIRST_PIPE_INSTANCE`. Canlı kipte dosya kökü yalnızca proje klasörü
(`live::project_folder`, kullanıcı kararı 2026-11-18). Undo adımı `pdftouch-doc`'ta yazarını taşır (`Note {by, label}`); ayrı günlük yok, yığınla
senkron kalır. `save`/`save_as`/`export_pages` pencerede Allow/Deny sorar (iş, `waiting_for: user`; Deny →
`denied_by_user`; sorulurken belgeye yazan çağrı `busy`). `run_action` adı `Action`'ın snake_case adıdır
(`Action::mcp_name`, şema enum'u pencereden gelir); pencere/diyalog açan ya da dosya yazanlar reddedilir.
**M6b için yer:** `Tool` + `ToolCall`'a `screenshot`/`mouse`/`key`/`type_text`/`ui_state` eklenir ve
`run_action` gibi `handle()` içinde `ActionRequest` benzeri bir kuyrukla pencereye devredilir
(`Server::take_actions` → `live.rs`); çizim ve olay verme `slintapp.rs`'te.

### Canlı kip, M6b (sanal girdi)

`screenshot`/`mouse`/`key`/`type_text`/`ui_state` `run_action` gibi `ActionRequest` kuyruğuyla (`WindowCall`)
pencereye gider; `live.rs` `take_window_work` ile `slintapp.rs`'e verir, cevap orada yazılır (sanal olay
sırasında durum ödünç tutulmaz: pencerenin kendi geri çağrıları onu ödünç alır). Görüntü **Slint'in kendi
çiziminden** (`Window::take_snapshot`, software renderer) — ekran DC'si/BitBlt yok; `dialog`/`page_area`
bu resimden kırpılır (diyalog kutusunun boyu `dialog-box-*` özelliğinden). Olaylar
`Window::dispatch_event` ile (`PointerMoved/Pressed/Released`, `KeyPressed/Released`); gerçek imleç
oynamaz, `SendInput` yok. `page_pt` → piksel: sayfanın `PageFrame::view` matrisi + sayfa alanının
pencere konumu ve kaydırması (`area-x/y`, `area-content-x/y`). Tuşlar `KeyName` enum'u (64 tuş) +
ctrl/shift/alt. Sınırlar: kullanıcı son 1 sn içinde fare/klavye kullandıysa `busy` (`live::USER_QUIET`,
winit olayından ölçülür); Allow/Deny açıkken sanal girdi `denied_by_user` ("only the user can answer
this"); simge durumunda `unavailable`. `ui_state` `menu_open` vermez (Slint menünün açık olduğunu
söylemiyordu; iced sürümünde de yok); yerine `minimized`.

### Kullanıcı kararları (M0, 2026-11-17)
- JSON: **`serde_json`** (yalnızca `pdftouch-mcp`'de); ileride istenirse kendi çözücümüz.
- Feedback: **`docs/mcp-todo.md`**.
- Geri alma: **ortak yığın**, kullanıcı ve yapay zeka birlikte çalışır, ikisi de geri alır (12. prensip).
- Diske yazma/silme: **kullanıcı onayı şart** (6. ve 9. prensip).
- Canlı kipte ekran görüntüsü + **sanal fare/klavye** (yalnızca uygulama penceresi).
- Crate adı: **`pdftouch-mcp`** (onaylandı).

---

## 8. Bağlanma (Claude Code)

Köke `.mcp.json` konmaz (kök kuralı); sunucu kullanıcı ayarına eklenir. `<proje>` = bu klasör.

```
# Başsız: kendi belgelerini açar, yalnızca --root altında; yazma için --allow-write
claude mcp add pdftouch -- "<proje>\target\release\pdftouch-mcp.exe" --root "<pdf klasörü>" --feedback "<proje>\docs\mcp-todo.md"

# Canlı: açık PDF Touch+ penceresiyle birlikte çalışır (kaydetme pencerede Allow/Deny ister)
claude mcp add pdftouch-live -- "<proje>\target\release\pdftouch-mcp.exe" --live --feedback "<proje>\docs\mcp-todo.md"
```
`--hizli` kipinde güncel sunucu `target\debug\pdftouch-mcp.exe`, `--ltosuz`'da `target\ltosuz\`, tam derlemede `target\release\`dır; eski bir exe yeni araçları göstermez (M-8): `help` ilk satırda sürümü ve araç sayısını söyler.
**HTTP kapısı (M-7, `--http <port>`):** tarayıcıdaki bir ajan (Chrome eklentisi) süreç başlatamaz, boruya
erişemez; bunun için aynı JSON-RPC düz HTTP ile, **yalnızca `127.0.0.1`**'de, sırayla tek istek / tek cevap.
```
# Canlı pencereye köprü (önerilen): istek boruyla pencereye gider
"<proje>\target\release\pdftouch-mcp.exe" --live --http 8765 --allow-origin https://claude.ai
# Başsız: kendi belgeleri, --root / --allow-write kuralları aynı
"<proje>\target\release\pdftouch-mcp.exe" --root "<pdf klasörü>" --http 8765
```
- **Belirteç:** her başlangıçta yeni (32 rastgele bayt, `getrandom`, 64 hex), dosyaya yazılır:
  varsayılan `%LOCALAPPDATA%\PDFTouch\mcp-http-token.txt` (`--token-file <dosya>` ile değişir). Yol stderr'e
  yazılır, belirtecin kendisi hiçbir loga yazılmaz. Kullanıcı dosyadaki belirteci ajanın sohbetine yapıştırır.
- **Her istek:** `POST /mcp` (ya da `/`), gövde tek JSON-RPC mesajı, başlık `X-Token: <belirteç>` (yoksa/yanlışsa 403).
  `Host` `127.0.0.1:<port>` ya da `localhost:<port>` olmalı (DNS rebinding → 403). `Origin` varsa
  `--allow-origin` listesinde olmalı (yoksa 403); cevapta yalnızca o kaynak döner (`Access-Control-Allow-Origin: *` **yok**).
  `OPTIONS` ön uçuşu izinli kaynağa 204 (Chrome'un `Private-Network` isteği dahil). Bildirim 202, cevap 200 `application/json`.
- **Sınırlar:** başlık 16 KB (431), gövde 12 MB (413), `Content-Length` şart (411), okuma 10 sn (408), GET 405.
  Pencere 300 sn içinde cevap vermezse `busy`. Pencere yoksa köprünün kendi cevapları (`unavailable`).
- Not: köprü boruyu tek bağlantıyla kullanır; aynı anda bir stdio `--live` köprüsü de bağlıysa ikincisi
  boruya bağlanamaz: o zaman araç çağrıları `unavailable` döner ve mesaj "pencere başka bir köprüye bağlı"
  der (pencere hiç açık değilse mesaj "pencere açık değil"). Boru, pencereyle (ayrı süreç) konuşmanın yoludur;
  pencerenin kendisinin HTTP dinlemesi büyük plandadır (`docs/DURUM.md > Sıradaki adımlar`).

`pdfium.dll` exe'nin yanında olmalı (Derle.bat dağıtım klasörüne koyar). Bayraklar: `--root <klasör>` (çoklu),
`--allow-write`, `--redact`, `--feedback <dosya>`, `--live`, `--http <port>`, `--token-file <dosya>`, `--allow-origin <kaynak>` (çoklu).

## 9. Elle denenecekler (pencerede; testlerde geçti, gerçek pencerede denenmedi)

- [ ] Form doldurma (`fill_form`): gerçek bir form PDF'inde doldur, `save_as` ile kaydet, PDFium'un (pencere) ve başka bir okuyucunun (tarayıcı/Acrobat) değeri gösterdiğine bak; Türkçe karakterli metin (`NeedAppearances` yolu), radyo düğmesi ve açılır liste.
- [x] Canlı kipte `save_as` → Allow: dosya yazılıyor; Deny: `denied_by_user` (2026-11-18, kullanıcı bastı). Ajan Allow'a basamaz; izin sistemi de engelliyor.
- [x] Pencerede elle yapılan düzenleme `history`'de `by: user` (2026-11-18).
- [ ] Ctrl+Z gerçek pencerede yapay zekanın adımını da geri alıyor (testte geçiyor).
- [ ] Fareyi oynatırken gelen sanal girdi `busy` alıyor; pencere simge durumundayken `unavailable`.
- [x] Gerçek pencerede `screenshot(target: dialog)` onay penceresini doğru kırpıyor (2026-11-18).
- [ ] Sağ tık menüsü sanal fareyle.
- [ ] Ekran ölçeği %100'den farklıyken `page_area` kırpması ve `page_pt` tıklaması.
- [x] Canlı kipte dosya kökü proje klasörüyle sınırlandı (2026-11-18, kullanıcı kararı).
- [x] `Derle.bat` ajan ortamında da temiz (2026-11-18): sorun `NoDefaultCurrentDirectoryInExePath`, çağrı `.\Derle.bat`.

## 10. Bilinen sapmalar

- `add_text` konumu taban çizgisi başlangıcı (uygulama: kutunun sol üst köşesi).
- `ui_state`'te `menu_open` yok (Slint bildirmiyordu, iced'de de eklenmedi); yerine `minimized`.
- `key` kendi 64 tuşluk `KeyName` enum'unu kullanır (app'in `Key`'i yalnızca kısayol tuşları).
- `new_document` belgeyi dirty açar (`Document::new_with` gibi); kapatmak `discard:true` ister.
- Renk ayrıştırma ve yazı boyutu sınırı app'ten kopyalandı (pdftouch-mcp app'e bağlanamaz).
- `list_documents` canlı kipte yolu `\?\C:\...` (Windows uzun yol öneki) ile gösteriyor; işlevsel değil, görünüm.
