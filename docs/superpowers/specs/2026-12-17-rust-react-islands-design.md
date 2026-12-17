# Desain Platform Pembelajaran Intera — Rust SSR + React Islands

- Tanggal: 2026-12-17
- Status: Menunggu approval
- Pendekatan terpilih: Rust (Axum) SSR monolith + React Islands (Vite), konten offline pre-generated

## 1. Intent dan Masalah

Platform pembelajaran web (anatomi) yang konten utamanya adalah hasil render
HTML + SVG dari Claude skill "anatomy". Pertanyaan awal: apakah layak dibangun
dengan Rust? Jawaban analisis: ya. Karena konten bersifat statis/immutable,
beban platform bukan pada framework render, melainkan pada ingest konten yang
aman, penyajian, serta pencatatan kuis/progres — sweet spot Rust.

## 2. Keputusan yang Dikunci

1. **Model generasi konten: offline pre-generated.** Skill anatomy menghasilkan
   materi lebih dulu; platform tidak memanggil Claude per-request siswa.
   Materi dapat ditinjau manusia sebelum terbit (penting untuk konten medis).
2. **Scope MVP: baca materi + kuis + progres, dengan login.** Tanpa pembayaran,
   tanpa panel admin web (penerbitan lewat CLI ingest).
3. **Manifest diterbitkan skill anatomy** sebagai artefak terpisah di samping
   HTML/SVG, dengan `data-part-id` stabil per struktur SVG (§6.2).
4. **Semua lesson wajib login.** Katalog dan halaman lesson authenticated;
   hanya `/login` dan `/register` yang publik.
5. **Registrasi publik terbuka.** Verifikasi email dan reset password adalah
   pasca-MVP (kecuali diminta eksplisit kemudian).
6. **Lesson selesai** bila semua part pada versi aktif pernah dilihat **dan**
   setiap soal kuis pernah dijawab benar minimal sekali. Retry tidak dibatasi;
   semua attempt tercatat.
7. **Progres bertahan lintas versi per `part_id`** (§6.4). **Review medis**
   tidak dimodelkan di sistem pada MVP: operator yang menjalankan
   `intera-ingest` dan mempublikasikan versi adalah publisher tepercaya;
   peninjauan materi terjadi di luar platform.
8. **Arsitektur: Rust SSR + React Islands.**
   - Axum (Rust) merender shell halaman secara SSR (Maud) dan melayani API.
   - Fragmen HTML/SVG tersanitasi disuntikkan server ke dalam shell.
   - React (TypeScript, Vite) hanya menghidupkan island interaktif:
     `SvgExplorer` dan `QuizIsland`.
   - Tanpa JavaScript, lesson tetap terbaca (progressive enhancement):
     daftar part dirender server sebagai fallback.

## 3. Goals, Non-Goals, Anti-Goals

### Goals

- Menyajikan katalog lesson (authenticated) dan lesson SVG dengan cepat via SSR,
  serta tetap terbaca tanpa JavaScript.
- Interaksi SVG: klik/highlight part → panel info; jawaban kuis dinilai server.
- Progres belajar per-part dan per-lesson tersimpan per pengguna.
- Pipeline ingest yang memvalidasi dan memsanitasi output skill anatomy
  sebelum terbit; konten versi, dapat di-rollback.
- Satu binary + satu container untuk deployment MVP (di samping PostgreSQL).

### Non-Goals (MVP)

- Generasi AI runtime/on-demand, pembayaran, panel admin web, mode offline/PWA.
- Realtime/kolaborasi, rekomendasi adaptif berbasis ML.
- Full SPA ataupun full-WASM (Leptos/Yew/Dioxus) — ditolak pada tahap ini.

### Anti-Goals (kegagalan proyek)

- Menyajikan HTML/SVG hasil AI mentah *tanpa* sanitasi/CSP di origin yang sama
  dengan cookie sesi (XSS). Ini kegagalan keamanan, bukan sekadar bug.
  Ketegangan yang disadari: arsitektur memilih origin yang sama (bukan iframe
  sandbox) demi kesederhanaan dan progressive enhancement, sehingga pertahanan
  bergantung pada sanitasi + CSP + larangan script dari konten (§6.3). Jika
  spike menunjukkan output anatomy membutuhkan JavaScript sendiri, keputusan
  isolasi ini wajib ditinjau ulang sebelum Fase 1.
- Kuis hanya tertanam di HTML sehingga tidak bisa dinilai server.
- Kontrak id part SVG tidak stabil sehingga island bergantung pada scraping DOM.

## 4. Constraints dan Asumsi

- **Asumsi A1 (perlu verifikasi di spike):** output skill anatomy berisi HTML
  dengan SVG inline dan elemen part yang dapat diberi `id` stabil
  (mis. `data-part-id="femur"`). Jika hanya berisi file HTML mandiri tanpa
  konvensi id, spike harus menetapkan konvensi itu pada format output skill.
- Konten hasil AI diperlakukan sebagai *untrusted content* selamanya.
- Bahasa antarmuka: Bahasa Indonesia (konten mengikuti bahasa output skill).
- Skala MVP: satu instance, PostgreSQL tunggal; katalog lesson ratusan–ribuan.

## 5. Approaches yang Dipertimbangkan

| Pendekatan | Tradeoff | Keputusan |
|---|---|---|
| A. Monolit SSR Rust + JS islands tipis (+React di sini) | Satu stack dominan, operasional murah, terbaca tanpa JS; interaktivitas dibatasi pada island | **Dipilih**, dengan React sebagai implementasi island |
| B. Rust API + SPA React penuh / Leptos WASM | Ekosistem interaktif matang (React) atau satu bahasa (Leptos); dua stack atau risiko komponen/compile-time | Ditolak untuk MVP: kesederhanaan SSR lebih berharga; island memberi 80% nilai interaktif dengan biaya kecil |
| C. Static-first hybrid (build statis ke CDN + API Rust) | Termurah/tercepat di skala besar; personalisasi/DRM lebih sulit; pipeline build lebih berat | Jalur evolusi pasca-MVP: fragmen dan aset lesson dapat dipindah ke object storage/CDN tanpa mengubah API |

## 6. Arsitektur

```
[Claude Skill: anatomy]  (offline, di luar sistem)
        │  output: HTML + SVG (+ manifest versi awal)
        ▼
[intera-ingest]  CLI Rust, binary terpisah dalam workspace yang sama
        │  parse → sanitasi (ammonia) → ekstraksi SVG → validasi referensi
        │  → tulis content/<slug>/v<n>/{lesson.html, manifest.json} + sha256
        ▼
[PostgreSQL]  users, courses, lessons, content_versions, parts,
              quiz_questions, quiz_options, attempts, lesson_progress, sessions
        ▲  import (transaksional, idempotent per slug+version)
[Axum / intera]  SSR shell (Maud) + API JSON
        │  GET  /                      katalog (SSR, ?q= pencarian)
        │  GET  /lessons/:slug         lesson (auth): shell + fragmen tersanitasi
        │  GET|POST /login /register /logout
        │  POST /api/progress/parts    catat part dilihat (auth)
        │  POST /api/quiz/attempts     nilai server, simpan attempt (auth)
        │  GET  /api/me/progress       ringkasan progres (auth)
        ▼
[Assets statis]  bundle island Vite (hashed) di /assets/islands/
[React Islands]  SvgExplorer, QuizIsland — di-mount dari data-island/data-props
```

### 6.1 Kontrak mount island

Server merender, misalnya:

```html
<div data-island="svg-explorer"
     data-props="{&quot;lessonSlug&quot;:&quot;femur&quot;,&quot;version&quot;:3,&quot;parts&quot;:[{&quot;id&quot;:&quot;femur&quot;,&quot;label&quot;:&quot;Femur&quot;,&quot;description&quot;:&quot;...&quot;}]}">
  <!-- fallback SSR: SVG + daftar part sebagai teks -->
</div>
```

Satu `<script type="module">` bundle island dimuat sekali per halaman (di
`<head>`, `defer` bawaan module). Entry island tunggal
(`web/src/islands/main.tsx`) memindai `[data-island]`, membaca props JSON
ter-escape HTML, dan me-mount root React per island secara idempotent
(guard `data-island-mounted`). Props divalidasi terhadap tipe TypeScript yang
mencerminkan struct Serde di Rust (`web/src/islands/types.ts`, ditulis manual
untuk MVP, dilengkapi field `version` pada payload).

**Aturan pemisahan payload (wajib):** props adalah DTO publik yang dibangun
khusus di Rust — tidak pernah serialisasi mentah dari `manifest_json`.
`correct_option_id`, `correct_part_id`, dan `explanation` tidak boleh ada di
props/DOM. Untuk soal `identify_part`, kepingan jawaban tidak dikirim; prompt
menamai struktur dalam bahasa manusia (mis. "Klik *caput femoris*") dan server
membandingkan `part_id` hasil klik. `explanation` hanya dikembalikan API
setelah attempt tersimpan.

### 6.2 Kontrak konten (manifest)

Sumber kebenaran hasil ingest adalah `manifest.json` berversi. **Asal-usul
manifest (keputusan pemilik):** manifest adalah artefak terpisah yang
diterbitkan skill anatomy *di samping* HTML/SVG — bukan hasil ekstraksi prosa
HTML oleh ingest. Ingest hanya memvalidasi dan memsanitasi; ia tidak menebak
jawaban kuis dari teks.

```json
{
  "schema_version": 1,
  "slug": "femur",
  "title": "Femur",
  "summary": "...",
  "objectives": ["..."],
  "estimated_minutes": 10,
  "parts": [
    {"id": "femur", "label": "Femur", "description": "...", "aliases": []}
  ],
  "quiz": [
    {
      "id": "femur-1",
      "type": "multiple_choice",
      "prompt": "Tulang terpanjang adalah...",
      "options": [{"id": "a", "text": "..."}],
      "correct_option_id": "b",
      "explanation": "..."
    },
    {
      "id": "femur-2",
      "type": "identify_part",
      "prompt": "Klik bagian yang ditunjukkan...",
      "part_id": "caput-femoris"
    }
  ]
}
```

Aturan validasi ingest (gagal = ingest ditolak, tidak ada penerbitan parsial):

- Setiap `parts[].id` ada persis sekali di SVG sebagai `data-part-id`;
  `parts[].id` unik, `quiz[].id` unik, tidak ada id kosong.
- Setiap `quiz[type=identify_part].part_id` merujuk part yang valid.
- Setiap `correct_option_id` ada di options; minimal 2 opsi per soal;
  `id` opsi unik per soal.
- `slug` pada manifest sama dengan nama direktori sumber ingest.
- Fragmen lolos sanitasi tanpa `<script>`, event handler, atau URL `javascript:`.
- `content_sha256` = SHA-256 atas byte `manifest.json` + byte `"\n"` + byte
  `lesson.html` tersanitasi. Direktori versi hasil ingest immutable
  (`content/<slug>/v<n>/`); ingest menulis ke direktori temp lalu rename
  atomik, tidak pernah menimpa versi terbit. Sumber kebenaran artefak adalah
  filesystem versi tersebut; baris DB adalah proyeksi/indeksnya — pointer
  `current_version_id` hanya menunjuk versi yang direktori dan import DB-nya
  sama-sama berhasil, sehingga rollback tidak menunjuk file yang hilang.

### 6.3 Keamanan konten tidak tepercaya

- `ammonia` allowlist termasuk tag/atribut SVG yang diperlukan, tanpa
  `script`, `foreignObject`, event handler (`on*`), dan `href` non-aman.
- CSP: `default-src 'self'`, `script-src 'self'`, `object-src 'none'`,
  `base-uri 'self'`, `frame-ancestors 'self'`. `style-src 'self' 'unsafe-inline'`
  adalah tradeoff sadar karena SVG hasil generate memakai inline style —
  didokumentasikan, ditinjau ulang setelah spike melihat output nyata.
- Jawaban kuis selalu dinilai di server; klien hanya mengirim `option_id`.
- Sesi: cookie `HttpOnly`, `SameSite=Lax`, `Secure` di production; password
  di-hash Argon2 (kebijakan minimal 12 karakter); login di-rate-limit;
  rotasi sesi setelah login berhasil.
- CSRF: semua form SSR bertoken CSRF per-sesi (divalidasi server); logout
  hanya `POST`, tidak pernah `GET`. API JSON yang dipanggil island wajib
  memeriksa sesi + header kustom, bukan cookie polos saja.
- Vektor SVG yang wajib masuk fixture uji sanitasi: `<script>`, `foreignObject`,
  `xlink:href`/`href` `javascript:`, `<use>` eksternal, `<animate>`/`<set>`,
  `style` berisi `url()`/`expression`, dan semua atribut `on*`.

### 6.4 Data model (ringkas)

- `users(id, email unique, password_hash, display_name, created_at)`
- `sessions(id, user_id, expires_at)` — store sesi di DB.
- `courses(id, slug, title)`, `lessons(id, course_id, slug unique, title, sort_order)`
- `content_versions(id, lesson_id, version, manifest_json, content_sha256, published_at)`
  — pointer `lessons.current_version_id` = yang aktif; rollback = tukar pointer.
- `parts(id, version_id, part_id, label, description)` dan
  `quiz_questions(id, version_id, qid, type, prompt, correct_option_id, part_id, explanation)`,
  `quiz_options(question_id, option_id, text, sort_order)`
- `lesson_progress(user_id, version_id, part_id, viewed_at)` unique per ketiganya.
- `quiz_attempts(id, user_id, question_id, selected_option_id NULL, selected_part_id NULL, is_correct, created_at)`
  — tepat satu kolom terisi sesuai tipe soal; `quiz_questions` menyimpan
  `correct_option_id NULL` *atau* `correct_part_id`, tepat satu sesuai tipe.
- `lesson_progress(user_id, lesson_id, part_id, viewed_at)` — sengaja **tidak**
  terikat `version_id`: progres bertahan lintas versi selama `part_id` stabil
  (keputusan pemilik, §2). Kelengkapan lesson dihitung terhadap daftar part
  versi aktif ditambah aturan kuis di §2 poin 6.
- Semua PK memakai UUID. Format error API JSON: `{ "error": { "code": "...", "message": "..." } }`.
- Cache: `/assets/islands/*` (nama hashed) `Cache-Control: public, max-age=31536000, immutable`;
  halaman lesson `private, max-age=0, must-revalidate` dengan `ETag` dari `content_sha256`.
  Pencarian katalog MVP memakai `ILIKE`; pg_trgm/full-text hanya jika katalog tumbuh.

## 7. Struktur Repo yang Direncanakan

```
Cargo.toml                  workspace: intera (server) + intera-ingest (bin)
src/                        server Axum: routes, templates (Maud), db, auth
src/bin/intera-ingest.rs    CLI ingest
migrations/                 sqlx migrations PostgreSQL
content/<slug>/v<n>/        artefak terbit immutable per versi: lesson.html + manifest.json
web/                        Vite + React + TS
  src/islands/main.tsx      registry island (SvgExplorer, QuizIsland)
  src/islands/types.ts      cerminan struct Serde
tests/                      fixtures sanitasi, integrasi Axum/SQLx, golden ingest
Dockerfile                  multi-stage: node build → cargo build → runtime slim
docker-compose.yml          app + PostgreSQL untuk dev/prod lokal
```

## 8. Strategi Pengujian

- **Unit:** sanitizer melawan fixture berbahaya (script dalam SVG, `onload`,
  `xlink:href="javascript:..."`, `foreignObject`) — semua harus terstrip.
- **Ingest:** golden-file test manifest; ingest fixture tidak valid harus error.
- **Integrasi:** Axum via `tower::ServiceExt` + PostgreSQL test (sqlx offline /
  container); alur login→buka lesson→jawab kuis→progres terekam.
- **Frontend:** Vitest untuk mapping klik part SVG→state dan skoring pratinjau
  `QuizIsland` (otoritatif tetap di server).
- Test-driven-development berlaku untuk fitur di luar spike.

## 9. Fase Implementasi (ringkas; rencana detail menyusul)

0. **Spike (gate):** ambil satu output nyata skill anatomy; verifikasi Asumsi A1,
   kemampuan ammonia pada SVG nyata, dan bentuk mount island. Output spike:
   keputusan CSP final + contoh manifest golden. Spike bersifat throwaway
   kecuali artefaknya.
1. Fondasi: workspace, Axum + Maud shell, PostgreSQL/sqlx migrasi, Docker.
2. Ingest CLI + skema konten, satu lesson contoh terbit end-to-end (tanpa React).
3. Auth (register/login/logout/sesi) + proteksi rute.
4. React Islands: `SvgExplorer` (klik part, panel info, fallback SSR).
5. `QuizIsland` + API penilaian server + `lesson_progress`.
6. Katalog/pencarian SSR, aksesibilitas (fokus keyboard pada part SVG, teks
   alternatif), hardening CSP, polish.

## 10. Keputusan Builder (boleh diubah builder tanpa mengubah desain)

- Maud dipilih atas Askama/Tera: fragment terkomposisi type-safe di Rust,
  escaping eksplisit — `PreEscaped` hanya untuk fragmen tersanitasi.
- `sqlx` untuk query ter-check saat kompilasi (mode offline `.sqlx` di CI).
- Satu bundle entry island untuk MVP; split per-island kemudian.
- Migrasi DB dijalankan saat boot (`sqlx::migrate!` embedded).
- ID memakai UUID; error API JSON berbentuk `{error:{code,message}}`.
- Pencarian MVP: `ILIKE`; cache aset hashed immutable, lesson `private` +
  `ETag` per `content_sha256` (§6.4).
- `types.ts` island ditulis manual untuk MVP (disertai field `version` pada
  payload props); generasi otomatis dari Serde (`ts-rs`) adalah optimasi later.
- Mount island idempotent (guard `data-island-mounted`); bundle dimuat sekali.
- `explanation` kuis ditampilkan hanya setelah server menyimpan attempt;
  retry attempt tidak dibatasi MVP (semua attempt tercatat); definisi
  selesai terkunci di §2 poin 6.
- Token CSRF per-sesi pada form SSR; logout hanya `POST`; rotasi sesi
  pasca-login (§6.3).

## 11. Keputusan Pemilik (builder check, 2026-12-17)

Terjawab dan terkunci di §2: manifest diterbitkan skill dengan `data-part-id`
stabil; lesson wajib login; registrasi publik terbuka; definisi selesai =
semua part dilihat + semua kuis benar minimal sekali; progres bertahan per
`part_id`; review medis oleh operator CLI sebagai publisher tepercaya.

Tersisa satu hal operasional, bukan keputusan desain:

- **T1:** Lokasi satu contoh output nyata skill anatomy (HTML/SVG +
  `manifest.json`) untuk spike Fase 0 — gate sebelum Fase 1. Pemilik akan
  menyiapkan contohnya; path-nya disampaikan saat approval desain.
