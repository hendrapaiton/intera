# Runbook Intera — verifikasi E2E & operasi lesson pertama

Status: Task 9 selesai 2026-12-17. Seluruh suite hijau dan alur E2E Docker
terverifikasi nyata (bukan hanya test unit/integrasi).

## Hasil verifikasi (bukti eksekusi)

| Cek | Perintah | Hasil |
|---|---|---|
| Rust full suite | `cargo test` (DATABASE_URL ke `intera_test`, `-j 1`) | **49 passed / 0 failed** (termasuk `tests/security_test.rs` 3/3: CSP persis, tanpa `<script>` konten, `GET /logout` 405 + API tanpa header kustom 403) |
| Frontend | `cd web && npx vitest run` | **10/10 passed** (5 SvgExplorer + 5 QuizIsland) |
| Build image | `docker compose build app` | **exit 0** → `intera-app:latest` (multi-stage node → rust → debian slim non-root) |
| Health | `GET /healthz` pada app container | `200 ok` dengan header CSP persis Global Constraints |
| Publish fixture | `intera-ingest publish` (di container, lihat bawah) | `{"slug":"femur","version":1,"reused_existing":false}`, file `content/femur/v1/{lesson.html,manifest.json}` di volume |
| Re-publish konten sama | publish ulang source yang sama | `reused_existing:true`, tidak ada versi baru |
| Rollback | `intera-ingest rollback --slug femur --to-version 1` | `{"rolled_back":true,...}` |
| Alur pengguna E2E | skrip `task-9-e2e.ps1` (register → lesson → part → kuis) | **semua cek PASS**: lesson memuat bundle hashed `/assets/islands/*.js`, **tidak** memuat `correct_option_id`/`correct_part_id`/teks `explanation` sebelum attempt, `GET /logout` 405, 5 part tercatat 204, 4 attempt benar, attempt terakhir `lessonComplete:true`, `GET /api/me/progress` → `complete:true` |

## Menjalankan (Docker)

```powershell
docker compose up -d            # db (postgres:17) + app
curl.exe http://localhost:3000/healthz   # -> ok
```

Port host app bisa diganti lewat `APP_PORT` (lihat `.env.example`);
`COOKIE_SECURE=true` wajib di belakang HTTPS produksi nyata.

## Menerbitkan lesson pertama ( femur = fixture contoh)

Sumber lesson adalah direktori bernama sama dengan `manifest.slug`,
berisi `manifest.json` + `lesson.html`. Publish dijalankan **di dalam
container app** agar menulis ke volume `content_data` yang sama dengan
yang disajikan server:

```powershell
# 1) salin direktori sumber ke container (nama direktori harus = slug)
docker compose cp tests/fixtures/femur app:/tmp/femur

# 2) publish (validasi + sanitasi + tulis versi immutable + commit DB)
docker compose exec app intera-ingest --content-dir /app/content publish --source /tmp/femur
# -> {"slug":"femur","version":1,"content_sha256":"...","reused_existing":false}
```

Untuk konten nyata, ganti langkah 1 dengan direktori output skill anatomy
(`manifest.json` + `lesson.html`) — gate contoh nyata pada dokumen spike
(`docs/spikes/2026-12-17-anatomy-output.md`) tetap berlaku sebelum konten
produksi pertama: sesuaikan allowlist bila output nyata membawa tag/atribut
di luar inventaris spike.

## Rollback

```powershell
docker compose exec app intera-ingest --content-dir /app/content rollback --slug femur --to-version 1
```

Rollback hanya mengembalikan pointer `lessons.current_version_id`;
progres pengguna per `part_id` tidak terikat versi sehingga tidak hilang.

## Catatan lingkungan (Ruling R14)

Di mesin pengembang ini image lokal `node:22-alpine` dan
`rust:1-bookworm` gagal `exec format error` (layer korup di Docker
Desktop; terbukti via `docker run` langsung, dan memburuk sampai engine
500/EOF hingga Docker Desktop di-restart). Dockerfile memakai
`node:22-bookworm-slim` dan `rust:slim-bookworm` untuk stage build —
keduanya terverifikasi jalan; runtime tetap `debian:bookworm-slim`
non-root sehingga hasil akhir tidak berubah.
