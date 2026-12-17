# Spike Task 0 — Format Output Anatomy (Gate)

- Tanggal: 2026-12-17
- Acuan: spec §4 Asumsi A1, §6.2, §9 Fase 0; plan Task 0
- Artefak: `tests/fixtures/femur/manifest.json`, `tests/fixtures/femur/lesson.html`

## Status: PROVISIONAL per Ruling R2 (wajib dibaca)

**Temuan spike ini bersifat PROVISIONAL.** Pada saat spike dijalankan, pemilik
belum menyediakan path ke output nyata skill anatomy (Ruling R2). Sesuai
instruksi controller, task tidak berhenti; fixture dibangun **sintetis,
persis mengikuti contoh format spec §6.2** — bukan salinan output skill nyata.

Konsekuensinya:

- Inventaris tag/atribut di bawah adalah inventaris **fixture sintetis ini**,
  yang dirancang wajar-ala-output-skill (satu SVG inline, tanpa `<script>`,
  dengan inline `style`), bukan bukti mengenai output skill yang sesungguhnya.
- Keputusan CSP dan allowlist Task 2 yang diturunkan darinya bersifat
  sementara dan harus ditinjau ulang begitu contoh nyata tersedia.
- **Gate tetap berlaku:** verifikasi terhadap satu contoh nyata (HTML/SVG +
  `manifest.json` dari skill anatomy) wajib dilakukan **sebelum konten
  produksi pertama diterbitkan**, per spec §9 Fase 0 dan §11 T1. Task 1–6
  boleh berjalan di atas fixture sintetis ini; penerbitan konten nyata tidak.

## Fixture yang dibangun

`tests/fixtures/femur/manifest.json` — sesuai §6.2, teks Bahasa Indonesia:

- `schema_version: 1`, `slug: "femur"`, title/summary/objectives (4 butir),
  `estimated_minutes: 10`.
- 5 part: `femur`, `caput-femoris`, `trochanter-major`, `condylus-medialis`,
  `condylus-lateralis` — masing-masing `id`/`label`/`description`/`aliases` (2 alias).
- 4 soal kuis: 2 `multiple_choice` (`femur-1`, `femur-2`; opsi a–d,
  `correct_option_id` + `explanation`) dan 2 `identify_part`
  (`femur-3` → `caput-femoris`, `femur-4` → `trochanter-major`;
  `part_id` + `explanation`).
  Catatan: contoh §6.2 tidak menampilkan `explanation` pada `identify_part`;
  fixture ini tetap menyediakannya sesuai ruling Task 0, karena aturan
  "explanation tidak pernah di DOM sebelum attempt" (Global Constraints)
  hanya bermakna bila field itu ada untuk semua tipe soal.

`tests/fixtures/femur/lesson.html` — fragmen (bukan dokumen penuh):

- `<section>` berisi judul `<h1>`, paragraf intro, daftar
  objectives (`<h2>` + `<ul>`), satu SVG inline, dan paragraf catatan.
- Satu `<svg viewBox="0 0 400 560">` dengan `<title>`, `<desc>`, `<path>`
  (corpus), `<circle>` ×3 (caput femoris, kedua condylus), `<rect>`
  (trochanter major), dan `<text>` ×5 sebagai label.
- **Setiap part muncul persis sekali** sebagai elemen ber-`data-part-id`
  (diverifikasi: tiap `data-part-id="<id>"` berjumlah tepat 1).
  Elemen `<text>` label sengaja tidak membawa `data-part-id` agar tidak
  terdeteksi sebagai part ganda oleh validasi §6.2.
- Inline `style` dipakai pada 3 elemen part + 5 elemen `<text>`
  (8 atribut `style` total) — disengaja, untuk keputusan CSP.
- Tanpa `<script>`, tanpa `<style>`, tanpa event handler.

## Inventaris tag → disimpan / di-strip + alasan

| Tag | Keputusan | Alasan |
|---|---|---|
| `section` | Simpan | Pembungkus fragmen lesson; tidak berbahaya. Perlu ditambah eksplisit ke allowlist (tidak ada di default ammonia, lihat §Uji ammonia). |
| `h1`, `h2`, `h3`, `p`, `ul`, `ol`, `li`, `strong`, `em` | Simpan | Prosa lesson standar; sudah di default ammonia. |
| `svg` | Simpan | Wadah gambar; wajib untuk island `SvgExplorer`. Perlu ditambah eksplisit. |
| `path` | Simpan | Geometri part (corpus femur). Perlu ditambah eksplisit. |
| `circle`, `rect`, `ellipse`, `line`, `polyline`, `polygon` | Simpan | Geometri part primitif (caput, condylus, trochanter). `ellipse`/`line`/`polyline`/`polygon` tidak ada di fixture sintetis, tetapi wajar ada di output nyata → masuk allowlist kandidat Task 2, verifikasi ulang saat gate contoh nyata. |
| `g` | Simpan (kandidat) | Pengelompokan part SVG yang lazim; tidak ada di fixture ini. Bila `g` membawa `data-part-id`, aturan persis-sekali tetap berlaku per grup. |
| `defs` | Simpan bersyarat (kandidat) | Umumnya hanya berisi definisi; wajib tanpa `<script>`/referensi eksternal di dalamnya. Tidak ada di fixture ini. Tinjau saat gate. |
| `text`, `tspan` | Simpan | Label part di dalam SVG (`tspan` kandidat, tidak ada di fixture). |
| `title`, `desc` | Simpan | Aksesibilitas SVG (`role="img"` + `aria-label` mengandalkan keduanya). |
| `script` | **Strip, selalu** | Konten tidak tepercaya tidak pernah membawa JS sendiri (spec §6.3, anti-goal §3). |
| `style` (elemen) | **Strip** (provisional) | Tidak ada di fixture sintetis. Bila output nyata memakai `<style>` untuk class SVG, keputusan ini dan keputusan CSP wajib ditinjau ulang saat gate contoh nyata — jangan diam-diam mengizinkan. |
| `foreignObject` | **Strip, selalu** | Vektor XSS klasik (HTML di dalam SVG); §6.3. |
| `use`, `animate`, `set`, `animateTransform`, `animateMotion` | **Strip** | `<use>` eksternal dan animasi SMIL adalah vektor §6.3 (`<use>` eksternal, `<animate>`/`<set>`); tidak dibutuhkan fixture. |
| `a` di dalam SVG | Strip atribut berbahaya | Bila muncul, hanya `href`/`xlink:href` fragment `#…` lokal yang boleh dipertimbangkan Task 2; `javascript:` dan URL eksternal wajib strip. Tidak ada di fixture. |
| Komentar HTML `<!-- … -->` | Strip | Diamati ter-strip oleh ammonia pada uji (lihat bawah); komentar tidak dibutuhkan konten dan dapat menyembunyikan payload. |

### Atribut → disimpan / di-strip + alasan

| Atribut | Berlaku pada | Keputusan | Alasan |
|---|---|---|---|
| `data-part-id` | elemen part SVG | Simpan | Kontrak stabil §6.2; wajib persis sekali per part. Tidak ada di default ammonia → tambah eksplisit sebagai atribut generik. |
| `viewBox` | `svg` | Simpan | Skala kanvas SVG; tanpa ini gambar rusak. Case `viewBox` (camelCase) terbukti selamat lewat Builder ammonia (lihat bawah). |
| `d`, `cx`, `cy`, `r`, `x`, `y`, `width`, `height`, `rx`, `viewBox` | geometri | Simpan | Geometri dasar SVG. |
| `fill`, `stroke`, `stroke-width`, `text-anchor`, `font-size` | geometri/teks | Simpan | Presentation attributes; berfungsi sebagai fallback bila `style` di-strip. Tidak membawa URL/expression. |
| `style` | 3 part + 5 `text` di fixture (8×) | Simpan sementara, per keputusan CSP di bawah | Isi fixture hanya deklarasi presentasional (`fill`, `stroke`, `font-family`). Task 2 wajib menolak nilai berisi `url()`/`expression()` (§6.3) — ammonia saja tidak menjamin ini tanpa pengujian fixture berbahaya. |
| `class`, `id` | `section` (dan kandidat elemen lain) | Simpan | Hook styling/anchor; `id` pada `section` teramati selamat pada Builder. Catatan: `id` elemen part tidak dipakai fixture (kontraknya `data-part-id`). |
| `role`, `aria-label` | `svg` | Simpan | Aksesibilitas gambar. |
| Semua `on*` (`onclick`, `onload`, …) | — | **Strip, selalu** | Handler = eksekusi JS; tidak ada di fixture; §6.3. |
| `href`, `xlink:href` | — | **Strip** kecuali fragment lokal (`#id`) yang divalidasi Task 2 | `javascript:` adalah vektor §6.3. Tidak ada di fixture. |
| Atribut tautan/media lain (`src`, `action`, `formaction`, …) | — | Strip | Tidak ada di fixture; muatan konten lesson adalah fragmen inline, bukan resource eksternal. |

Tidak ada event handler bawaan, `<script>`, atau `<style>` dalam fixture
sintetis ini — sesuai desainnya sebagai contoh format §6.2, bukan bukti
mengenai kebiasaan skill nyata (lihat status provisional).

## Uji kelayakan ammonia (contoh throwaway, sudah dihapus)

Contoh `examples/spike_sanitize.rs` dijalankan atas fixture dengan dua pass,
lalu file contohnya **dihapus** sebelum commit (artefaknya dipertahankan:
fixture + catatan ini). Dependensi `ammonia = "4"` di `Cargo.toml`/`Cargo.lock`
dipertahankan karena Task 2 membutuhkannya.

### Pass 1 — `ammonia::clean` (default)

Seluruh SVG **hilang**: setelah pass default, `data-part-id` kelima part,
`<svg>`, `<path>`, `<circle>`, `<rect>`, `<text>`, `<title>`, `<desc>`,
`<section>`, dan semua `style=` berjumlah 0; teks di dalam `<text>` ikut
hilang. Prosa HTML (`h1`, `p`, `ul`, `li`, `strong`) selamat.

Kesimpulan: default `ammonia::clean` **tidak cukup** — Task 2 wajib memakai
`ammonia::Builder` dengan allowlist SVG eksplisit (sebagaimana spec §6.3
mengisyaratkan "allowlist termasuk tag/atribut SVG yang diperlukan").

### Pass 2 — Builder dengan allowlist kandidat Task 2

Dengan menambah tag `svg, path, circle, rect, text, title, desc, g, defs, section`,
atribut generik `data-part-id, class, style`, dan atribut per-tag sebagaimana
tabel di atas, hasil: **kelima `data-part-id` selamat tepat 1×**, `viewBox`
selamat dengan case aslinya, 8 atribut `style` selamat, komentar HTML ter-strip.
Fixture lolos utuh secara struktural (selain normalisasi serialisasi ammonia,
mis. `<path …></path>`).

Batas uji ini: allowlist kandidat hanya membuktikan *fixture jinak* selamat.
Keamanan terhadap vektor §6.3 (`<script>` dalam SVG, `foreignObject`,
`xlink:href="javascript:…"`, `<use>` eksternal, `<animate>`, `on*`,
`style` berisi `url()`) adalah pekerjaan fixture berbahaya + test Task 2,
bukan kesimpulan spike ini.

## Keputusan CSP `style-src` (provisional)

Untuk fixture sintetis ini: **`style-src 'self' 'unsafe-inline'` cukup dan
memang dibutuhkan** — 8 atribut `style` inline pada part/label akan terblokir
tanpa `'unsafe-inline'`. Ini konsisten dengan tradeoff sadar spec §6.3.

Alternatif perketatan yang dicatat untuk Task 2 (belum diputuskan): strip
atribut `style` saat sanitasi dan andalkan presentation attributes
(`fill`/`stroke`/…) yang sudah menduplikasi sebagian besar isi `style`
fixture — kecuali `font-family` pada `<text>`. Keputusan final **ditunda
sampai gate contoh nyata**, karena kebiasaan skill nyata (elemen `<style>`
per-class vs inline style per-elemen) belum teramati. Hingga gate itu,
Global Constraints mengunci `style-src 'self' 'unsafe-inline'` apa adanya.

## Konfirmasi aturan part & konvensi id (provisional)

- Aturan §6.2 "setiap `parts[].id` persis sekali sebagai `data-part-id`"
  terpenuhi oleh konstruksi fixture (5 part × tepat 1) dan dapat diverifikasi
  secara mekanis oleh ingest (Task 3).
- Format id memakai kebab-case stabil (`caput-femoris`, bukan `caput_femoris`
  atau `CaputFemoris`) — konsisten dengan contoh spec; verifikasi ulang
  terhadap kebiasaan skill nyata saat gate.
- Fixture tidak membutuhkan JavaScript sendiri; bila output nyata ternyata
  membutuhkannya, isolasi origin wajib ditinjau ulang sebelum Fase 1
  (spec §3 anti-goal) — flag ini dicatat sebagai risiko gate, bukan temuan.

## Re-verifikasi empiris (2026-12-17, Rust developer)

Spike dijalankan ulang dengan contoh throwaway ber-assert
(`cargo run --example spike_sanitize`, exit 0, lalu contoh dihapus kembali)
untuk menutup dua Minor review Task 0 pertama — bukan lagi klaim tanpa log:

- Invarian §6.2 fixture terverifikasi programatis: slug = nama direktori,
  5 part unik dan masing-masing persis 1× sebagai `data-part-id="…"`,
  4 soal (id unik, semua ber-`explanation`), MC ≥2 opsi unik dengan
  `correct_option_id` valid, `identify_part` menunjuk part valid,
  0 `<script>`/`<style>`/`on*`/`javascript:`, tepat 8 atribut `style`.
- Pass 1 (`ammonia::clean`): seluruh SVG ter-strip (`data-part-id` = 0),
  prosa (`<h1>` dst.) selamat — menegaskan Task 2 wajib `Builder`.
- Pass 2 (`Builder`): kelima `data-part-id` selamat 1×, `viewBox` utuh,
  8 `style` selamat, komentar ter-strip.
- **Tag kandidat kini teruji empiris** (Minor #1 review pertama): snippet
  sintetis `ellipse, line, polyline, polygon, tspan, g, defs` semuanya
  selamat lewat Builder yang sama. Tetap kandidat untuk output nyata —
  Task 2 wajib menguji ulang dengan fixture berbahaya, bukan mewarisi ini.
- **Atribut `id` kini dipin eksplisit** (Minor #2): `id` ditambahkan sebagai
  atribut generik + per-tag `section`; output mempertahankan
  `<section class="lesson" id="femur">`. (Hitungan substring `id="femur"`
  = 2 karena ikut cocok di dalam `data-part-id="femur"` — bukan duplikasi.)
- Catatan hitung: penyebutan `data-part-id` di dalam komentar HTML fixture
  tidak dihitung sebagai kemunculan part; yang dihitung adalah
  `data-part-id="…"` persis.

## Yang masih harus diverifikasi pada contoh nyata (gate)

1. Tag/atribut riil skill (termasuk `<style>`/class-based styling, `defs`/`use`
   internal, gradient, transform, dsb.) → sesuaikan tabel inventaris + allowlist Task 2.
2. Apakah `style` inline benar-benar dipakai skill, dan isinya → kunci keputusan CSP final.
3. Apakah konvensi `data-part-id` persis-sekali sudah dipakai skill, atau harus
   ditetapkan sebagai syarat format output (Asumsi A1).
4. Bentuk `manifest.json` riil vs skema §6.2 (nama field kuis `identify_part`,
   keberadaan `explanation`, `aliases`, `estimated_minutes`).

## Konfirmasi CSP final untuk MVP (Task 9, 2026-12-17)

CSP dikunci persis Global Constraints plan:
`default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'; style-src 'self' 'unsafe-inline'`.
Pembuktian: `tests/security_test.rs` (header sama persis pada `/login` dan
`/lessons/femur`, halaman lesson tanpa `<script>` dari konten) hijau dalam
full suite 49/49, dan header yang sama teramati pada respons E2E Docker
nyata (lihat `docs/runbook.md`). `'unsafe-inline'` pada `style-src`
dipertahankan karena fixture membawa `style` inline (8 atribut, terverifikasi
selamat lewat sanitizer) — perketatan hanya setelah contoh nyata membuktikan
style bisa di-strip tanpa merusak tampilan.
