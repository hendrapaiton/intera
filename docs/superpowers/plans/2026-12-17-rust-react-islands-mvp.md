# Intera Rust + React Islands MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Platform pembelajaran anatomi. Axum (Rust) SSR + PostgreSQL menyajikan katalog/lesson yang wajib login; materi offline HTML+SVG dari skill anatomy divalidasi/disuntikkan oleh CLI ingest; React Islands (`SvgExplorer`, `QuizIsland`) memberi interaksi klik-part dan kuis dengan penilaian server dan progres tersimpan.

**Architecture:** Satu crate Rust `intera` (edition 2024) berisi library bersama + dua binary: `intera` (server) dan `intera-ingest` (CLI) — memenuhi struktur spec §7 tanpa kompleksitas workspace multi-crate. Server SSR (Maud) merender shell, fallback tanpa-JS, dan container island dengan DTO publik; fragmen lesson tersimpan sebagai artefak immutable terversi di filesystem, DB adalah proyeksi/indeksnya. React+Vite (TypeScript) dibangun terpisah menjadi satu bundle hashed yang di-serve dari `/assets/islands/`.

**Tech Stack:** Rust 2024, Tokio, Axum, Maud, sqlx (PostgreSQL, mode offline di CI), serde/serde_json, ammonia, scraper, argon2, sha2, clap, uuid; Vite, React 19, TypeScript, Vitest + Testing Library; Docker + docker-compose.

**Spec:** `docs/superpowers/specs/2026-12-17-rust-react-islands-design.md`

## Global Constraints

- Konten offline pre-generated; platform tidak pernah memanggil Claude/AI per-request.
- Manifest diterbitkan skill anatomy sebagai artefak terpisah di samping HTML/SVG, dengan `data-part-id` stabil; ingest hanya memvalidasi + memsanitasi, tidak mengekstrak jawaban dari prosa HTML.
- Konten hasil AI = untrusted content selamanya; fragmen tidak pernah disajikan mentah di luar `ammonia` + CSP.
- `correct_option_id`, `correct_part_id`, `explanation` tidak pernah ada di props island/DOM sebelum attempt tersimpan.
- CSP: `default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'; style-src 'self' 'unsafe-inline'`.
- `content_sha256` = SHA-256(byte `manifest.json` + byte `"\n"` + byte `lesson.html` tersanitasi).
- Direktori versi immutable `content/<slug>/v<n>/`; pointer `lessons.current_version_id` hanya menunjuk versi yang file + baris DB-nya sama-sama lengkap.
- Lesson selesai = semua part versi aktif pernah dilihat DAN setiap soal pernah benar minimal sekali; retry tidak dibatasi, semua attempt tercatat.
- `lesson_progress(user_id, lesson_id, part_id, viewed_at)` — tidak terikat `version_id`; progres bertahan lintas versi per `part_id` stabil.
- Semua lesson wajib login; hanya `/login` dan `/register` publik. Registrasi publik terbuka; verifikasi email/reset password pasca-MVP.
- Password Argon2, minimal 12 karakter; sesi cookie `HttpOnly`, `SameSite=Lax`, `Secure` di production; rotasi sesi pasca-login; CSRF token per-sesi pada form SSR; logout hanya `POST`.
- Semua PK UUID. Error API JSON: `{ "error": { "code": "...", "message": "..." } }`.
- Cache: `/assets/islands/*` → `public, max-age=31536000, immutable`; halaman lesson → `private, max-age=0, must-revalidate` + `ETag` = `content_sha256`. Pencarian MVP: `ILIKE`.
- Bahasa antarmuka: Bahasa Indonesia.
- TDD untuk semua fitur di luar Task 0 (spike).

## Review Focus

1. SVG/HTML jahat dari skill (script, `foreignObject`, `xlink:href="javascript:…"`, `<use>` eksternal, `<animate>`, handler `on*`, CSS `url()`) mencapai browser pengguna yang sedang login → harus terstrip oleh sanitizer di Task 2 (fixture per vektor) dan tidak ada `<script>` dari konten di halaman lesson (Task 5).
2. Kunci jawaban bocor lewat page source/props sebelum dijawab → Task 5+6 menguji body lesson tidak memuat `correct_option_id`, `correct_part_id`, maupun teks `explanation` dari fixture.
3. Ingest fixture tidak valid atau import DB gagal di tengah → tidak boleh ada baris versi baru, pointer tidak berubah, direktori versi terbit tidak tertimpa (Task 3).
4. Publish versi baru lesson yang sedang dipelajari → progres part yang sama tidak hilang, part baru mengintervensi status selesai (Task 3 + Task 6).
5. Request tanpa sesi / tanpa header kustom / `GET /logout` / form tanpa CSRF → ditolak (redirect login, 403, atau 405), tidak pernah menulis attempt/progress (Task 4 + Task 6).

## File Structure

```
Cargo.toml                     crate intera; deps bersama server + ingest
src/lib.rs                     re-export modul library
src/main.rs                    binary server: bangun AppState, router, listen
src/bin/intera-ingest.rs       binary CLI publish/rollback
src/config.rs                  AppConfig::from_env() (DATABASE_URL, PORT, CONTENT_DIR, ASSETS_DIR, PUBLIC_ASSETS_DIR, COOKIE_SECURE)
src/db.rs                      pool, query katalog/lesson/versi, is_lesson_complete
src/content/mod.rs             tipe Manifest/part/quiz (serde), validasi
src/content/sanitize.rs        sanitize_fragment() ammonia allowlist, extract_part_ids()
src/content/store.rs           tulis versi atomik (temp+rename), baca fragmen versi, content_sha256()
src/auth/mod.rs                password argon2, sesi DB, extractor AuthUser, require_auth
src/auth/csrf.rs               token CSRF per sesi (generate/verify, hash di DB)
src/auth/rate_limit.rs         rate-limit login per-IP+email (in-memory, single instance)
src/web/mod.rs                 router Axum, middleware CSP/security headers, static assets
src/web/pages.rs               Maud: layout, login/register, katalog, lesson (+fallback, container island)
src/web/dto.rs                 DTO publik SvgExplorerProps / QuizPublicProps + builder dari Manifest
src/web/api.rs                 handler /api/progress/parts, /api/quiz/attempts, /api/me/progress; error JSON
migrations/20260000000001_init.sql   seluruh skema spec §6.4
tests/fixtures/femur/          lesson.html + manifest.json contoh (hasil spike Task 0)
tests/fixtures/malicious/      fragmen per vektor XSS untuk sanitizer
tests/content_test.rs tests/ingest_test.rs tests/auth_test.rs tests/web_test.rs tests/api_test.rs
web/package.json web/vite.config.ts web/tsconfig.json
web/index.html                 tidak dipakai produksi; Vite lib-mode entry islands
web/src/islands/main.tsx       registry: scan [data-island], mount idempotent
web/src/islands/types.ts       cermin DTO Rust (manual) + tipe event
web/src/islands/SvgExplorer.tsx
web/src/islands/QuizIsland.tsx
web/src/islands/api.ts         fetch wrapper (header kustom intera-client: 1)
web/src/islands/*.test.tsx     Vitest
docker-compose.yml             postgres + app (dev/prod lokal)
Dockerfile                     multi-stage node → cargo → runtime slim non-root
docs/spikes/2026-12-17-anatomy-output.md   catatan spike Task 0
```

---

### Task 0: Spike — Format Output Anatomy Nyata (Gate)

**Files:**
- Create: `docs/spikes/2026-12-17-anatomy-output.md`
- Create (throwaway, dihapus sebelum Task 2): `examples/spike_sanitize.rs`
- Create: `tests/fixtures/femur/lesson.html`, `tests/fixtures/femur/manifest.json` (salinan fixture dari output skill)
- Reference: spec §4 Asumsi A1, §6.2, §9 Fase 0

**Interfaces:**
- Consumes: satu path output skill anatomy dari pemilik (HTML/SVG + `manifest.json`) — **gate: tanpa ini task berhenti dan meminta path; jangan mengarang format**.
- Produces: (a) daftar tag/atribut SVG nyata yang harus masuk allowlist Task 2; (b) keputusan final CSP `style-src`; (c) fixture golden untuk Task 2/3/5; (d) konfirmasi/penyesuaian aturan "setiap part persis sekali sebagai `data-part-id`".

- [ ] **Step 1:** Dapatkan path contoh output dari pemilik; salin ke `tests/fixtures/femur/` tanpa diubah. Jika path tidak tersedia, hentikan task dan laporkan — jangan lanjut ke Task 1 dengan format karangan.
- [ ] **Step 2:** Inventarisasi output: tag SVG terpakai, atribut (`style`, `class`, `id`, event handler bawaan skill?), apakah ada `<script>`/`<style>` dari skill, dan pemetaan 1-part-1-elemen. Tulis ke `docs/spikes/2026-12-17-anatomy-output.md` dengan tabel tag→disimpan/di-strip + alasan.
- [ ] **Step 3:** Uji kelayakan kasar: jalankan fragmen melalui `ammonia` dalam contoh throwaway `examples/spike_sanitize.rs`; catat mana yang selamat/rusak. Contoh throwaway dihapus sebelum Task 2; artefaknya (fixture + catatan) dipertahankan.
- [ ] **Step 4:** Tentukan keputusan CSP final (`style-src` tetap `'unsafe-inline'` atau bisa diperketat) dan konvensi id final; tulis sebagai kesimpulan spike. Jika output ternyata membutuhkan JavaScript sendiri, tandai wajib-tinjau-ulang isolasi origin per spec §3 anti-goal sebelum Fase 1.
- [ ] **Step 5:** Commit: `docs(spike): anatomy output inventory and fixture` berisi catatan + fixture.

### Task 1: Fondasi — Crate, Config, DB, Health, Docker Compose Dev

**Files:**
- Create: `src/lib.rs`, `src/config.rs`, `src/db.rs`, `src/web/mod.rs` (router minimal `GET /healthz` saja — task berikutnya memperluas file ini), `migrations/20260000000001_init.sql`, `docker-compose.yml`, `.env.example`, `.gitignore` (sesuaikan)
- Modify: `Cargo.toml`, `src/main.rs`

**Interfaces:**
- Consumes: `DATABASE_URL`, `PORT` (default 3000), `CONTENT_DIR` (default `content`), `ASSETS_DIR` (default `web/dist`), `COOKIE_SECURE` (default `false` untuk lokal).
- Produces: `AppConfig::from_env() -> Result<AppConfig, ConfigError>`; `AppState { pool: PgPool, config: AppConfig }`; `db::connect(&AppConfig) -> Result<PgPool, sqlx::Error>` menjalankan `sqlx::migrate!()`; router dasar dengan `GET /healthz -> 200 "ok"`; skema penuh spec §6.4 dalam satu migrasi awal:

```sql
users(id UUID PK, email TEXT UNIQUE NOT NULL, password_hash TEXT NOT NULL, display_name TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())
sessions(id TEXT PK, user_id UUID REFERENCES users ON DELETE CASCADE, csrf_token_hash TEXT NOT NULL DEFAULT '', expires_at TIMESTAMPTZ NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())
courses(id UUID PK, slug TEXT UNIQUE NOT NULL, title TEXT NOT NULL)
lessons(id UUID PK, course_id UUID REFERENCES courses, slug TEXT UNIQUE NOT NULL, title TEXT NOT NULL, sort_order INT NOT NULL DEFAULT 0, current_version_id UUID NULL)
content_versions(id UUID PK, lesson_id UUID NOT NULL REFERENCES lessons, version INT NOT NULL, manifest_json JSONB NOT NULL, content_sha256 TEXT NOT NULL, file_rel_path TEXT NOT NULL, published_at TIMESTAMPTZ NOT NULL DEFAULT now(), UNIQUE(lesson_id, version))
parts(id UUID PK, version_id UUID NOT NULL REFERENCES content_versions ON DELETE CASCADE, part_id TEXT NOT NULL, label TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', UNIQUE(version_id, part_id))
quiz_questions(id UUID PK, version_id UUID NOT NULL REFERENCES content_versions ON DELETE CASCADE, qid TEXT NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('multiple_choice','identify_part')), prompt TEXT NOT NULL, correct_option_id TEXT NULL, correct_part_id TEXT NULL, explanation TEXT NOT NULL DEFAULT '', UNIQUE(version_id, qid))
quiz_options(id UUID PK, question_id UUID NOT NULL REFERENCES quiz_questions ON DELETE CASCADE, option_id TEXT NOT NULL, text TEXT NOT NULL, sort_order INT NOT NULL DEFAULT 0, UNIQUE(question_id, option_id))
lesson_progress(user_id UUID NOT NULL REFERENCES users ON DELETE CASCADE, lesson_id UUID NOT NULL REFERENCES lessons ON DELETE CASCADE, part_id TEXT NOT NULL, viewed_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY(user_id, lesson_id, part_id))
quiz_attempts(id UUID PK, user_id UUID NOT NULL REFERENCES users, question_id UUID NOT NULL REFERENCES quiz_questions, selected_option_id TEXT NULL, selected_part_id TEXT NULL, is_correct BOOLEAN NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())
```
`lessons.current_version_id` FK ke `content_versions(id)` ditambahkan via `ALTER TABLE` setelah tabel versi dibuat dalam migrasi yang sama.

- [ ] **Step 1: Write the failing test** — `tests/foundation_test.rs`: `healthz_returns_ok` (Axum `oneshot` ke router dari `main` yang terekspos sebagai `web::router(state)`), dan `#[sqlx::test(migrations = "./migrations")] migration_applies_and_tables_exist` yang memeriksa `information_schema` memuat kesembilan tabel.
- [ ] **Step 2: Run test to verify it fails** — `docker compose up -d db` lalu `DATABASE_URL=postgres://intera:intera@localhost:5432/intera_test cargo test --test foundation_test` → compile error (modul belum ada).
- [ ] **Step 3: Implement** — dependensi di `Cargo.toml`: `axum`, `tokio` (full), `tower`, `tower-http` (fs, trace), `sqlx` (runtime-tokio, postgres, uuid, time), `serde`, `serde_json`, `uuid` (v4, v7, serde), `time`; `docker-compose.yml` service `db` (postgres:17, env intera/intera, port 5432, volume). `main.rs` tipis: `#[tokio::main]`, config → pool+migrate → serve `web::router`.
- [ ] **Step 4: Run test to verify it passes** — perintah Step 2 → PASS; `cargo run` lalu `curl localhost:3000/healthz` → `ok`.
- [ ] **Step 5: Commit** — `feat(foundation): crate skeleton, config, migrations, healthz`.

### Task 2: Domain Konten — Manifest, Validasi, Sanitizer SVG

**Files:**
- Create: `src/content/mod.rs`, `src/content/sanitize.rs`, `src/content/store.rs`, `tests/content_test.rs`, `tests/fixtures/malicious/*.html`
- Modify: `Cargo.toml` (tambah `ammonia`, `scraper`, `sha2`, `thiserror`), `src/lib.rs`

**Interfaces:**
- Produces (dipakai Task 3, 5, 6 persis dengan nama ini):

```rust
pub struct Manifest { pub schema_version: u8, pub slug: String, pub title: String,
  pub summary: String, pub objectives: Vec<String>, pub estimated_minutes: Option<u32>,
  pub parts: Vec<ManifestPart>, pub quiz: Vec<ManifestQuestion> }
pub struct ManifestPart { pub id: String, pub label: String, pub description: String, pub aliases: Vec<String> }
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ManifestQuestion {
  MultipleChoice { id: String, prompt: String, options: Vec<ManifestOption>, correct_option_id: String, explanation: String },
  IdentifyPart { id: String, prompt: String, part_id: String, explanation: String },
}
pub struct ManifestOption { pub id: String, pub text: String }

pub fn sanitize_fragment(input: &str) -> String
pub fn extract_part_ids(html: &str) -> Vec<String>          // nilai data-part-id, urutan dokumen
pub fn validate_manifest(m: &Manifest, svg_part_ids: &[String], source_dir_name: &str) -> Result<(), Vec<String>>
pub fn content_sha256(manifest_bytes: &[u8], fragment_bytes: &[u8]) -> String  // hex lowercase
```

Allowlist `sanitize_fragment`: mulai dari `ammonia::Builder::default()`, tambahkan tag SVG dari inventaris spike Task 0 (minimum: `svg, g, path, circle, ellipse, rect, line, polyline, polygon, text, tspan, defs, use, title, desc`) — **tanpa** `script`, `foreignObject`, `animate`, `set`, `mpath`; atribut global SVG yang diizinkan: `viewBox, d, fill, stroke, stroke-width, opacity, transform, points, x, y, x1..y2, cx, cy, r, rx, ry, class, id, data-part-id, text-anchor, font-size, fill-opacity, stroke-linecap, stroke-linejoin`; semua `on*` terlarang; `href`/`xlink:href` hanya `#fragment` lokal, selain itu dihapus; `use` hanya referensi `#id` lokal.

- [ ] **Step 1: Write the failing tests** — `tests/content_test.rs`: (a) golden: parse `tests/fixtures/femur/manifest.json` → `slug == "femur"`; (b) validasi menolak: slug ≠ nama direktori, `part_id` ganda, part tanpa elemen SVG, soal `identify_part` ke part tak dikenal, `correct_option_id` tidak ada, <2 opsi, `quiz.id` ganda — masing-masing assert `Err` memuat pesan spesifik; (c) fixture malicious per vektor Review Focus #1: output `sanitize_fragment` tidak memuat substring terlarang (`<script`, `onload=`, `javascript:`, `<foreignObject`, `<animate`, `url(external)`), dan `data-part-id="femur"` tetap ada.
- [ ] **Step 2: Run test** — `cargo test --test content_test` → FAIL (compile error).
- [ ] **Step 3: Implement** modul sesuai interface; `validate_manifest` mengembalikan **semua** pelanggaran sekaligus (bukan berhenti di pertama).
- [ ] **Step 4: Run test** → PASS.
- [ ] **Step 5: Commit** — `feat(content): manifest types, validation, svg sanitizer`.

### Task 3: Ingest CLI — Publish & Rollback

**Files:**
- Create: `src/bin/intera-ingest.rs`, `src/content/ingest.rs`, `tests/ingest_test.rs`
- Modify: `Cargo.toml` (tambah `clap` derive untuk binary ingest saja)

**Interfaces:**
- Consumes: Task 2 (`Manifest`, `sanitize_fragment`, `validate_manifest`, `content_sha256`, `extract_part_ids`); Task 1 pool/migrasi (`#[sqlx::test]`).
- Produces:

```rust
pub struct IngestOutcome { pub slug: String, pub version: i32, pub content_sha256: String, pub reused_existing: bool }
pub async fn publish(pool: &PgPool, content_dir: &Path, source_dir: &Path) -> Result<IngestOutcome, IngestError>
pub async fn rollback(pool: &PgPool, slug: &str, to_version: i32) -> Result<(), IngestError>
```

CLI: `intera-ingest publish --source <dir> [--content-dir content]` dan `intera-ingest rollback --slug <slug> --to-version <n>`. `publish`: baca `manifest.json`+`lesson.html` dari source → sanitasi → validasi (nama direktori source harus = `manifest.slug`) → hitung sha → jika baris versi dengan sha sama sudah ada untuk lesson ini, kembalikan `reused_existing: true` tanpa menulis apa pun → tulis `content/<slug>/.tmp-<version>-<pid>/` lalu rename ke `v<n>` → dalam **satu transaksi DB**: upsert course `anatomi` (slug tetap, untuk MVP), upsert lesson, insert `content_versions`+`parts`+`quiz_questions`+`quiz_options`, set `current_version_id` → commit. Urutan file-dulu-baru-DB + pointer hanya dalam transaksi yang sama dengan baris versi menjamin pointer tidak menunjuk file hilang. `IngestError` varian: `Io`, `InvalidManifest(Vec<String>)`, `Database`.

- [ ] **Step 1: Write the failing tests** — `tests/ingest_test.rs` (`#[sqlx::test]`): (a) publish fixture femur → outcome version 1, baris `content_versions` 1, `parts` sesuai manifest, `current_version_id` ter-set, file `content/femur/v1/lesson.html` ada dan tersanitasi; (b) publish dua kali → `reused_existing`, tetap 1 versi; (c) publish fixture tidak valid (kopi fixture dengan `part_id` kuis ngawur) → `Err(InvalidManifest)`, jumlah baris versi tidak bertambah, tidak ada direktori `v2`; (d) publish v2 dengan part baru → progres lama untuk part yang sama masih ada (insert `lesson_progress` sebelum publish v2, assert tetap utuh), lalu `rollback` ke v1 mengubah pointer.
- [ ] **Step 2: Run test** → FAIL.
- [ ] **Step 3: Implement** `src/content/ingest.rs` + binary clap tipis yang hanya memanggilnya dan mencetak outcome JSON satu baris ke stdout.
- [ ] **Step 4: Run test** → PASS.
- [ ] **Step 5: Commit** — `feat(ingest): publish/rollback pipeline with immutable versions`.

### Task 4: Auth — Register, Login, Sesi, CSRF, Rate Limit

**Files:**
- Create: `src/auth/mod.rs`, `src/auth/csrf.rs`, `src/auth/rate_limit.rs`, `tests/auth_test.rs`
- Modify: `Cargo.toml` (tambah `argon2`), `src/web/mod.rs` (router sementara untuk endpoint auth JSON-free form-encoded)

**Interfaces:**
- Produces:

```rust
pub struct AuthUser { pub id: Uuid, pub email: String, pub display_name: String }  // FromRequestParts untuk sesi valid
pub async fn register(pool: &PgPool, email: &str, password: &str, display_name: &str) -> Result<AuthUser, AuthError>
pub async fn login(pool: &PgPool, email: &str, password: &str) -> Result<Session, AuthError>       // membuat sesi baru (rotasi: panggil delete_user_sessions dulu di handler)
pub async fn authenticate(pool: &PgPool, cookie: &str) -> Option<(AuthUser, Session)>
pub fn hash_password(pw: &str) -> Result<String, AuthError>
pub fn verify_password(pw: &str, hash: &str) -> bool
pub enum AuthError { InvalidEmail, WeakPassword, EmailTaken, InvalidCredentials }
pub struct Csrf; impl Csrf { pub fn issue(rng-token) -> String; pub fn verify(session, token) -> bool }  // simpan hash di sessions.csrf_token_hash
pub struct LoginRateLimiter { /* HashMap<(ip,email), Vec<Instant>> */ }
impl LoginRateLimiter { pub fn check(&self, ip: &str, email: &str) -> bool /* false = blokir */; pub fn record_failure(...); pub fn record_success(...); }
```

Sesi: token acak 32 byte base64url di cookie `intera_session` (`HttpOnly; SameSite=Lax; Path=/` + `Secure` bila `COOKIE_SECURE=true`); DB menyimpan **hash SHA-256 token** sebagai `sessions.id`, `expires_at` = 30 hari; `authenticate` menolak kedaluwarsa. Login gagal karena rate-limit → 429, dibatasi 5 kegagalan/15 menit per (IP,email). Handler form (dipakai Task 5): `POST /register`, `POST /login`, `POST /logout` (hapus sesi + cookie). Semua form memakai pola *double-submit* yang sama: `GET /login`/`GET /register` membuat token acak, menyimpannya di cookie `intera_csrf` (`HttpOnly; SameSite=Lax`) dan sebagai hidden field dalam form; `POST` memverifikasi cookie dan field cocok secara constant-time, selain itu `403`. Setelah login berhasil cookie CSRF dirotasi bersama sesi. Token CSRF per-sesi yang disimpan di DB (`sessions.csrf_token_hash`) dipakai untuk form terautentikasi (logout, dan registrasi ulang sesi).

- [ ] **Step 1: Write the failing tests** — `tests/auth_test.rs` (`#[sqlx::test]` + router oneshot): register→login→cookie sesi; password <12 ditolak (`WeakPassword`); email duplikat ditolak; login password salah → `InvalidCredentials`; `authenticate` dengan token kedaluwarsa → `None`; CSRF: `POST /login` tanpa token/invalid → 403; rate-limit: 5 kegagalan → upaya ke-6 benar sekalipun diblokir `check == false`.
- [ ] **Step 2: Run test** → FAIL.
- [ ] **Step 3: Implement** ketiga modul + handler auth di `src/web/mod.rs` dengan form-encoded body (`axum::Form`), redirect `303` ke `/` setelah login/register, `303` ke `/login` setelah logout.
- [ ] **Step 4: Run test** → PASS.
- [ ] **Step 5: Commit** — `feat(auth): register/login/session/csrf/rate-limit`.

### Task 5: SSR Shell — Layout, Katalog, Halaman Lesson (Tanpa React)

**Files:**
- Create: `src/web/pages.rs`, `src/web/dto.rs`, `tests/web_test.rs`
- Modify: `src/web/mod.rs` (CSP middleware, static `/assets/islands/`, rute auth-gated), `src/db.rs`

**Interfaces:**
- Consumes: `AuthUser` (Task 4), `Manifest` (Task 2), publish Task 3, `AppState`.
- Produces:

```rust
pub struct PublicPart { pub id: String, pub label: String, pub description: String }
pub struct SvgExplorerProps { pub lesson_slug: String, pub version: i32, pub parts: Vec<PublicPart> }
pub struct PublicOption { pub id: String, pub text: String }
pub struct PublicQuestion { pub id: String, pub kind: String /* "multiple_choice" | "identify_part" */, pub prompt: String, pub options: Vec<PublicOption> }
pub struct QuizIslandProps { pub lesson_slug: String, pub version: i32, pub questions: Vec<PublicQuestion> }
pub fn svg_explorer_props(m: &Manifest, version: i32) -> SvgExplorerProps
pub fn quiz_props(m: &Manifest, version: i32) -> QuizIslandProps   // options kosong untuk identify_part; tidak ada correct_*/explanation
pub async fn is_lesson_complete(pool: &PgPool, user_id: Uuid, lesson_id: Uuid, version_id: Uuid) -> bool  // db.rs, dipakai katalog & Task 6
```

Rute: `GET /` katalog (auth; `?q=` `ILIKE` pada judul lesson versi aktif; kartu berisi status selesai/belum), `GET /lessons/:slug` (auth; 404 bila slug tak ada/tanpa versi aktif), `GET /login`, `GET /register` (form + field CSRF dari Task 4), `POST /logout` (form di header). Lesson page: fragmen dibaca dari `content_versions.file_rel_path`, **disanitasi ulang** saat baca (defense-in-depth), dirender via `PreEscaped` di dalam `<div data-island="svg-explorer" data-props="…">` berisi fallback: SVG + `<ul>` part (label+deskripsi) untuk no-JS; setelahnya `<div data-island="quiz-island" data-props="…">` dengan fallback daftar prompt. Header lesson: judul, objectives, progress ringkas, tombol logout (POST). Middleware CSP sesuai Global Constraints pada semua respons HTML; `/assets/islands/` static dengan cache immutable; respons lesson `private, max-age=0` + `ETag: "<content_sha256>"` dan dukungan `If-None-Match → 304`.

- [ ] **Step 1: Write the failing tests** — `tests/web_test.rs`: (a) `GET /` tanpa sesi → `303` ke `/login`; (b) dengan sesi: `GET /lessons/femur` → 200, body memuat `data-part-id="femur"`, label part fallback, **tidak** memuat `correct_option_id`, nilai jawaban benar dari fixture, maupun teks `explanation` fixture (Review Focus #2); (c) header `Content-Security-Policy` memuat `default-src 'self'` dan `script-src 'self'`; (d) `If-None-Match` dengan sha versi aktif → `304`; (e) katalog `?q=fem` memuat femur, `?q=zzz` tidak.
- [ ] **Step 2: Run test** → FAIL.
- [ ] **Step 3: Implement** `pages.rs` (Maud), `dto.rs`, rute + middleware; seed rute memakai hasil Task 3 (`#[sqlx::test]` publish fixture di setup test).
- [ ] **Step 4: Run test** → PASS.
- [ ] **Step 5: Commit** — `feat(web): ssr shell, catalog, lesson page, public island dtos`.

### Task 6: API JSON — Progres Part & Penilaian Kuis Server

**Files:**
- Create: `src/web/api.rs`, `tests/api_test.rs`
- Modify: `src/web/mod.rs` (mount `/api`, guard header kustom), `src/db.rs`

**Interfaces:**
- Consumes: `AuthUser`, `is_lesson_complete` (Task 5), skema Task 1.
- Produces:

```rust
#[serde(rename_all = "camelCase")]
pub struct RecordPartRequest { pub lesson_slug: String, pub part_id: String }
#[serde(rename_all = "camelCase")]
pub struct SubmitAttemptRequest { pub question_id: String /*qid*/, pub selected_option_id: Option<String>, pub selected_part_id: Option<String> }
#[serde(rename_all = "camelCase")]
pub struct AttemptResponse { pub is_correct: bool, pub explanation: String,
  pub correct_option_id: Option<String>, pub correct_part_id: Option<String>, pub lesson_complete: bool }
```

`POST /api/progress/parts` (auth): validasi `part_id` ada di versi aktif lesson → upsert `lesson_progress` → `204`. `POST /api/quiz/attempts` (auth): qid harus milik versi aktif; tepat satu dari `selected_option_id`/`selected_part_id` terisi dan sesuai `kind` (pilih ganda vs identify) selain itu `400 INVALID_ATTEMPT`; nilai di server; insert `quiz_attempts`; respons `AttemptResponse` (+ `lesson_complete` dihitung ulang). `GET /api/me/progress`: daftar lesson milik katalog dengan `parts_viewed/parts_total`, `quiz_correct/quiz_total`, `complete`. Semua rute `/api` wajib header `intera-client: 1` (kecuali → `403`), menjawab `401 {error:{code:"unauthorized"}}` tanpa sesi. Semua error memakai format Global Constraints.

- [ ] **Step 1: Write the failing tests** — `tests/api_test.rs`: (a) tanpa header kustom → 403; tanpa sesi → 401; (b) record part valid → 204 dan baris ada; part ngawur → 404; (c) attempt MC benar → `is_correct:true` + `explanation` kini muncul; attempt salah → `false` + `correct_option_id`; attempt `identify_part` memakai `selected_option_id` → 400; (d) alur lengkap: catat semua part + jawab benar semua soal → `lesson_complete:true` di respons terakhir; (e) publish v2 (part sama + 1 part baru) → `/api/me/progress` menandai belum selesai karena part baru (Review Focus #4).
- [ ] **Step 2: Run test** → FAIL.
- [ ] **Step 3: Implement** handler sesuai interface.
- [ ] **Step 4: Run test** → PASS.
- [ ] **Step 5: Commit** — `feat(api): progress recording and server-side quiz scoring`.

### Task 7: React Island — SvgExplorer

**Files:**
- Create: `web/package.json`, `web/vite.config.ts`, `web/tsconfig.json`, `web/src/islands/types.ts`, `web/src/islands/main.tsx`, `web/src/islands/SvgExplorer.tsx`, `web/src/islands/api.ts`, `web/src/islands/SvgExplorer.test.tsx`, `web/src/islands/islands.css`
- Modify: `src/web/pages.rs` (script bundle dimuat sekali di layout `<head>` bila file ada di `ASSETS_DIR`), `.gitignore` (`web/node_modules`, `web/dist`)

**Interfaces:**
- Consumes: DTO Task 5 (`SvgExplorerProps`), kontrak event: island memancarkan `window.dispatchEvent(new CustomEvent('intera:part-selected', { detail: { partId } }))` pada setiap klik part (klik juga memberitahu QuizIsland Task 8).
- Produces: `SvgExplorer({ lessonSlug, version, parts }: SvgExplorerProps)` — delegasi klik pada kontainer: elemen terdekat `[data-part-id]` → set part aktif (kelas `part-active`), tampilkan panel label+deskripsi, `POST /api/progress/parts` via `api.ts` (fire-and-forget, satu retry setelah 500 ms, gagal diam-diam); keyboard: elemen `[data-part-id]` diberi `tabIndex=0` + `role=button` + `aria-label` label saat mount, `Enter/Space` memicu pemilihan yang sama; part tak dikenal di props diabaikan tanpa crash. `main.tsx`: scan `[data-island]`, parse `data-props`, mount sesuai nama (`svg-explorer`), guard `data-island-mounted`.

Vite config (keputusan tetap): `build.lib.entry = src/islands/main.tsx`, `formats: ['es']`, `build.manifest = true`, nama output `[name]-[hash]` di `web/dist/islands/`; CSS diekstrak ke satu file. Server me-resolve entry bundle melalui `ASSETS_DIR/.vite/manifest.json` (kunci = entry `main.tsx`, ambil field `file` dan `css`) untuk menyisipkan `<script type="module">` dan `<link rel="stylesheet">` di layout; bila manifest tidak ada (dev tanpa build), layout tetap valid tanpa script (fallback no-JS). Cache immutable hanya untuk file ber-hash.

- [ ] **Step 1: Write the failing tests** — `SvgExplorer.test.tsx` (Vitest + Testing Library): render dengan props fixture; klik elemen `data-part-id="femur"` → panel menampilkan label+deskripsi, `fetch` dipanggil ke `/api/progress/parts` dengan body benar, event `intera:part-selected` terpancar dengan `partId:"femur"`; klik elemen tanpa `data-part-id` → tidak ada fetch; props kosong → render fallback teks part.
- [ ] **Step 2: Run test** — `cd web && npm install && npx vitest run SvgExplorer` → FAIL.
- [ ] **Step 3: Implement** island + registry + `api.ts` (`recordPartViewed`, `submitAttempt` dengan header `intera-client: 1`).
- [ ] **Step 4: Run test** → PASS; `npm run build` menghasilkan bundle + manifest.
- [ ] **Step 5: Commit** — `feat(web): react SvgExplorer island with part events`.

### Task 8: React Island — QuizIsland

**Files:**
- Create: `web/src/islands/QuizIsland.tsx`, `web/src/islands/QuizIsland.test.tsx`
- Modify: `web/src/islands/main.tsx` (registrasi `quiz-island`), `web/src/islands/types.ts`

**Interfaces:**
- Consumes: `QuizIslandProps`/`PublicQuestion` (Task 5), `AttemptResponse` (Task 6), event `intera:part-selected` (Task 7).
- Produces: `QuizIsland({ lessonSlug, version, questions })` — daftar soal; MC: radio options + tombol "Periksa"; `identify_part`: prompt + instruksi "Klik struktur tersebut pada diagram", menunggu event part-selected (part aktif dari event ditandai sebagai pilihan), tombol "Periksa" aktif setelah ada pilihan. Submit → `POST /api/quiz/attempts`; tampilkan hasil benar/salah, `explanation`, dan jawaban benar dari respons; tombol "Coba lagi" mereset soal itu (attempt baru tercatat di server). State per-soal: `unanswered → submitting → answered(correct|wrong)`.

- [ ] **Step 1: Write the failing tests** — `QuizIsland.test.tsx` (fetch di-mock): MC benar → pesan benar + explanation dari respons; MC salah → jawaban benar ditandai; identify: dispatch `intera:part-selected` → tombol Periksa aktif, klik → fetch body memuat `selectedPartId`; "Coba lagi" mengembalikan soal ke unanswered.
- [ ] **Step 2: Run test** → FAIL.
- [ ] **Step 3: Implement** komponen + registrasi.
- [ ] **Step 4: Run test** → PASS (seluruh suite Vitest).
- [ ] **Step 5: Commit** — `feat(web): react QuizIsland with server-scored attempts`.

### Task 9: Hardening, Docker Produksi, Verifikasi End-to-End

**Files:**
- Create: `Dockerfile`, `docs/runbook.md` (checklist verifikasi E2E Step 4 + perintah publish/rollback lesson pertama)
- Modify: `docker-compose.yml` (service `app`), `docs/spikes/2026-12-17-anatomy-output.md` (konfirmasi CSP final), `.env.example` (lengkap)

**Interfaces:**
- Consumes: seluruh task sebelumnya. Produces: image satu container app + compose `db`+`app`; runbook publish lesson pertama.

Dockerfile multi-stage: `node:22-alpine` build `web` → salin `web/dist` ke stage Rust; `rust:1-bookworm` `cargo build --release` (dengan `SQLX_OFFLINE=true` memakai `.sqlx` hasil `cargo sqlx prepare` — bila prepare belum dijalankan, tambahkan langkah itu di task ini dan commit `.sqlx/`); runtime `debian:bookworm-slim`, user non-root `intera`, `COPY` binary + `web/dist` + `migrations` (migrasi embedded via `sqlx::migrate!` tetap dari kode) + direktori `content/` kosong, `EXPOSE 3000`, `ENTRYPOINT ["/usr/local/bin/intera"]`, env default `ASSETS_DIR=/app/web/dist`, `CONTENT_DIR=/app/content`. Compose: `app` tergantung `db` healthy, `DATABASE_URL` dari env compose, volume `content_data:/app/content`.

- [ ] **Step 1:** Tambahkan verifikasi keamanan sebagai test integrasi: `GET /lessons/femur` tidak memuat `<script` dari konten, header CSP persis Global Constraints, `GET /logout` → 405, `POST /api/quiz/attempts` tanpa header kustom → 403 (sebagian sudah di Task 5/6 — lengkapi yang kurang di sini).
- [ ] **Step 2: Run** seluruh suite: `cargo test`, `cd web && npx vitest run` → semua PASS.
- [ ] **Step 3: Implement** Dockerfile + compose app + `.sqlx` prepare bila perlu; bangun image.
- [ ] **Step 4: Verify E2E** — `docker compose up --build` → `curl /healthz`; jalankan `intera-ingest publish` pada fixture femur dari container/host ke volume yang sama; dengan `curl` cookie-jar: register → login → `GET /lessons/femur` memuat bundle script ber-hash → catat part → jawab semua soal benar → `GET /api/me/progress` menunjukkan `complete:true`. Respons tidak memuat kunci jawaban sebelum attempt. Catat hasil di `docs/runbook.md` (termasuk perintah publish lesson pertama yang sebenarnya dan rollback).
- [ ] **Step 5: Commit** — `feat(deploy): production dockerfile, compose, e2e verification`.

---

## Self-Review

- **Spec coverage:** §2 (8 keputusan) → Global Constraints + Task 4/5/6; §3 anti-goals → Review Focus #1/#2 + Task 0 Step 4; §4 A1 → Task 0 gate; §5 pendekatan terpilih → Task 5–8; §6.1 mount/props/anti-bocor → Task 5 DTO + Task 7 registry; §6.2 manifest/validasi/sha/immutable → Task 2+3; §6.3 keamanan → Task 2 allowlist, Task 4 sesi/CSRF/rate-limit, Task 5 CSP, Task 6 header kustom; §6.4 skema → Task 1 (termasuk koreksi `lesson_progress` tanpa `version_id`); §7 struktur → File Structure (crate tunggal dua binary sebagai penyederhanaan setara); §8 strategi uji → test per task; §9 fase 0–6 → Task 0,1,2+3,4,5+7,6+8,9; §10 keputusan builder → Global Constraints + Task 1/3/4/5 interfaces; §11 T1 → Task 0 gate. Tidak ada section spec tanpa task.
- **Step scan:** langkah yang hanya menyebut "implementasikan" selalu menunjuk interface yang diberi nama di blok Interfaces task yang sama; tidak ada "TBD"/"handle edge cases" tanpa menjadi test bernama (Review Focus #1–#5 masing-masing punya test di task pemiliknya).
- **Type consistency:** `SvgExplorerProps`/`QuizIslandProps`/`PublicQuestion`/`AttemptResponse`/`is_lesson_complete`/`publish`/`rollback`/`sanitize_fragment`/`validate_manifest`/`content_sha256` didefinisikan sekali di task produsennya dan dirujuk persis sama di task konsumen; nama event `intera:part-selected` dan header `intera-client: 1` konsisten Task 6–8.
- **Proportion:** plan ini panjang karena spec-nya satu sistem penuh; badan kode tidak ditranskripsikan — hanya signature, skema SQL (kontrak), dan assertion uji.
