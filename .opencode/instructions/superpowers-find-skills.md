# Integrasi find-skills × Superpowers — proyek intera

Project ini memasang dua lapis kemampuan OpenCode:

1. **Superpowers** (plugin di `opencode.json` root proyek — satu-satunya config OpenCode proyek ini):
   `superpowers@git+https://github.com/obra/superpowers.git`
   Menyediakan workflow proses (brainstorming, writing-plans, TDD,
   systematic-debugging, subagent-driven-development, verification-before-completion, dll.)
   dan bootstrap `using-superpowers` di setiap sesi top-level.
2. **find-skills** (skill project-local di `.opencode/skills/find-skills/`, sumber
   resmi `vercel-labs/skills`, tercatat di `skills-lock.json`):
   Mencari dan memverifikasi skill eksternal dari ekosistem `npx skills` / skills.sh.
   Semua skill proyek disimpan seragam di `.opencode/skills/` — OpenCode
   menemukannya otomatis sebagai source project `.opencode/skills`,
   jadi tidak perlu entri `skills` di `opencode.json` mana pun.
   Karena berada di source project, salinan ini didahulukan atas versi global
   `~/.agents/skills/find-skills` untuk proyek ini — sesuai aturan precedence
   OpenCode. Keduanya dari sumber Vercel yang sama; salinan proyek adalah
   snapshot yang terkunci lewat `skills-lock.json`.

## Urutan workflow untuk setiap tugas

1. **Superpowers dulu.** Ikuti bootstrap `using-superpowers`: periksa skill proses
   yang relevan sebelum bertindak (fitur baru → `brainstorming`, bug/test gagal →
   `systematic-debugging`, implementasi → `test-driven-development`, sebelum klaim
   selesai → `verification-before-completion`).
2. **find-skills bila butuh kapabilitas eksternal.** Jika tugas/domain mungkin sudah
   punya skill installable, atau user bertanya "bagaimana cara X" / "carikan skill X",
   muat skill `find-skills` dengan skill tool **sebelum menulis kode**, lalu:
   - Cek leaderboard https://skills.sh/ terlebih dahulu.
   - Jalankan `npx skills find <query>` dengan kata kunci spesifik.
   - Verifikasi kualitas sebelum merekomendasikan: jumlah installs (utamakan 1K+),
     reputasi sumber (organisasi resmi lebih dipercaya), GitHub stars repo yang
     benar-benar berisi `SKILL.md` tersebut (bukan sekadar menyebutnya di README),
     dan security audits di skills.sh.
   - Presentasikan opsi beserta install command-nya; minta persetujuan user sebelum
     memasang skill baru.
3. **Pasang untuk OpenCode, project-local:**

   ```powershell
   npx skills add <owner/repo@skill-name> -a opencode -p -y --copy
   ```

   CLI skills memasang hasil ke `.agents/skills/<skill-name>/`; pindahkan ke
   `.opencode/skills/<skill-name>/` agar seragam (dan hapus `.agents/` bila sudah
   kosong), lalu muat dengan skill tool memakai ID yang sama.
4. **Kembali ke Superpowers.** Skill domain hasil temuan dipakai sebagai input
   workflow Superpowers — jangan melewatkan brainstorming/planning/TDD/verification
   hanya karena skill domain sudah ditemukan.

## Catatan versi Vercel

`.opencode/skills/find-skills/SKILL.md` adalah versi resmi Vercel tanpa tambahan
khusus harness lain (tidak ada `scripts/install-skill.sh`). Skill ini menyarankan
instalasi global (`-g`); untuk proyek ini gunakan selalu mode project-local
`npx skills add ... -a opencode -p -y --copy` lalu pindahkan hasilnya ke
`.opencode/skills/` seperti langkah 3 di atas (PowerShell/Windows).

## Kapan tidak perlu find-skills

- Tugas yang sudah tercakup skill Superpowers bawaan (proses, TDD, debugging umum).
- Pertanyaan how-to biasa yang tidak terkait skill installable.

## Memperbarui

```powershell
npx skills update -p
```
