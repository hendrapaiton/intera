//! Pipeline ingest: validasi + sanitasi fixture lesson dari disk,
//! penerbitan versi immutable di filesystem, lalu proyeksi ke database
//! dalam satu transaksi (baris versi + pointer `current_version_id`).
//!
//! Urutan file-dulu-baru-DB + pointer hanya berubah di transaksi yang sama
//! dengan baris versi menjamin pointer tidak pernah menunjuk file hilang.
//! Bila transaksi DB gagal, direktori versi yang baru ditulis dibersihkan
//! (best effort) agar tidak ada versi yatim.

use std::path::Path;

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    Manifest, ManifestQuestion, content_sha256, extract_part_ids, sanitize_fragment,
    validate_manifest,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IngestOutcome {
    pub slug: String,
    pub version: i32,
    pub content_sha256: String,
    pub reused_existing: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest tidak valid: {}", .0.join("; "))]
    InvalidManifest(Vec<String>),
    #[error("database: {0}")]
    Database(#[from] sqlx::Error),
    #[error("tidak ditemukan: {0}")]
    NotFound(String),
}

/// Terbitkan satu lesson dari `source_dir` (berisi `manifest.json` +
/// `lesson.html`; nama direktori sumber harus sama dengan `manifest.slug`)
/// ke `content_dir/<slug>/v<n>/`.
pub async fn publish(
    pool: &PgPool,
    content_dir: &Path,
    source_dir: &Path,
) -> Result<IngestOutcome, IngestError> {
    let manifest_bytes = std::fs::read(source_dir.join("manifest.json"))?;
    let html_raw = std::fs::read_to_string(source_dir.join("lesson.html"))?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        IngestError::InvalidManifest(vec![format!("manifest.json tidak dapat di-parse: {e}")])
    })?;

    let sanitized = sanitize_fragment(&html_raw);
    let svg_part_ids = extract_part_ids(&sanitized);
    let source_dir_name = source_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    validate_manifest(&manifest, &svg_part_ids, source_dir_name)
        .map_err(IngestError::InvalidManifest)?;

    let sha = content_sha256(&manifest_bytes, sanitized.as_bytes());

    // Reuse: versi dengan sha sama untuk lesson ini sudah terbit.
    let lesson_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM lessons WHERE slug = $1")
        .bind(&manifest.slug)
        .fetch_optional(pool)
        .await?;
    let next_version: i32 = match lesson_id {
        Some(id) => {
            let existing: Option<i32> = sqlx::query_scalar(
                "SELECT version FROM content_versions WHERE lesson_id = $1 AND content_sha256 = $2",
            )
            .bind(id)
            .bind(&sha)
            .fetch_optional(pool)
            .await?;
            if let Some(version) = existing {
                return Ok(IngestOutcome {
                    slug: manifest.slug.clone(),
                    version,
                    content_sha256: sha,
                    reused_existing: true,
                });
            }
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM content_versions WHERE lesson_id = $1",
            )
            .bind(id)
            .fetch_one(pool)
            .await?
        }
        None => 1,
    };

    // Tulis versi immutable: temp dir lalu rename atomik ke v<n>.
    let slug_dir = content_dir.join(&manifest.slug);
    std::fs::create_dir_all(&slug_dir)?;
    let tmp_dir = slug_dir.join(format!(".tmp-{next_version}-{}", std::process::id()));
    if tmp_dir.exists() {
        std::fs::remove_dir_all(&tmp_dir)?;
    }
    let version_dir = slug_dir.join(format!("v{next_version}"));
    let write_result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&tmp_dir)?;
        std::fs::write(tmp_dir.join("manifest.json"), &manifest_bytes)?;
        std::fs::write(tmp_dir.join("lesson.html"), &sanitized)?;
        std::fs::rename(&tmp_dir, &version_dir)
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(IngestError::Io(e));
    }

    // Proyeksi DB dalam satu transaksi; pointer berubah hanya di sini.
    match insert_version(pool, &manifest, &sha, next_version).await {
        Ok(()) => Ok(IngestOutcome {
            slug: manifest.slug.clone(),
            version: next_version,
            content_sha256: sha,
            reused_existing: false,
        }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&version_dir);
            Err(e)
        }
    }
}

async fn insert_version(
    pool: &PgPool,
    manifest: &Manifest,
    sha: &str,
    version: i32,
) -> Result<(), IngestError> {
    let mut tx = pool.begin().await?;

    let course_id: Uuid = sqlx::query_scalar(
        "INSERT INTO courses (id, slug, title) VALUES ($1, 'anatomi', 'Anatomi') \
         ON CONFLICT (slug) DO UPDATE SET title = EXCLUDED.title RETURNING id",
    )
    .bind(Uuid::new_v4())
    .fetch_one(&mut *tx)
    .await?;

    let lesson_id: Uuid = sqlx::query_scalar(
        "INSERT INTO lessons (id, course_id, slug, title) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (slug) DO UPDATE SET title = EXCLUDED.title RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(course_id)
    .bind(&manifest.slug)
    .bind(&manifest.title)
    .fetch_one(&mut *tx)
    .await?;

    let version_id = Uuid::new_v4();
    let file_rel_path = format!("{}/v{version}", manifest.slug);
    let manifest_json = serde_json::to_value(manifest)
        .map_err(|e| IngestError::InvalidManifest(vec![format!("manifest: {e}")]))?;
    sqlx::query(
        "INSERT INTO content_versions \
         (id, lesson_id, version, manifest_json, content_sha256, file_rel_path) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(version_id)
    .bind(lesson_id)
    .bind(version)
    .bind(&manifest_json)
    .bind(sha)
    .bind(&file_rel_path)
    .execute(&mut *tx)
    .await?;

    for part in &manifest.parts {
        sqlx::query(
            "INSERT INTO parts (id, version_id, part_id, label, description) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(version_id)
        .bind(&part.id)
        .bind(&part.label)
        .bind(&part.description)
        .execute(&mut *tx)
        .await?;
    }

    for q in &manifest.quiz {
        let (kind, correct_option_id, correct_part_id, prompt, explanation) = match q {
            ManifestQuestion::MultipleChoice {
                prompt,
                options: _,
                correct_option_id,
                explanation,
                ..
            } => (
                "multiple_choice",
                Some(correct_option_id.as_str()),
                None,
                prompt.as_str(),
                explanation.as_str(),
            ),
            ManifestQuestion::IdentifyPart {
                prompt,
                part_id,
                explanation,
                ..
            } => (
                "identify_part",
                None,
                Some(part_id.as_str()),
                prompt.as_str(),
                explanation.as_str(),
            ),
        };
        let question_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO quiz_questions \
             (id, version_id, qid, kind, prompt, correct_option_id, correct_part_id, explanation) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(question_id)
        .bind(version_id)
        .bind(q.id())
        .bind(kind)
        .bind(prompt)
        .bind(correct_option_id)
        .bind(correct_part_id)
        .bind(explanation)
        .execute(&mut *tx)
        .await?;

        if let ManifestQuestion::MultipleChoice { options, .. } = q {
            for (i, opt) in options.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO quiz_options (id, question_id, option_id, text, sort_order) \
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(Uuid::new_v4())
                .bind(question_id)
                .bind(&opt.id)
                .bind(&opt.text)
                .bind(i as i32)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    sqlx::query("UPDATE lessons SET current_version_id = $1 WHERE id = $2")
        .bind(version_id)
        .bind(lesson_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

/// Kembalikan pointer lesson ke versi yang sudah terbit. Progres per
/// `part_id` tidak disentuh (bertahan lintas versi).
pub async fn rollback(pool: &PgPool, slug: &str, to_version: i32) -> Result<(), IngestError> {
    let version_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT v.id FROM content_versions v \
         JOIN lessons l ON l.id = v.lesson_id \
         WHERE l.slug = $1 AND v.version = $2",
    )
    .bind(slug)
    .bind(to_version)
    .fetch_optional(pool)
    .await?;
    let version_id = version_id.ok_or_else(|| {
        IngestError::NotFound(format!(
            "versi {to_version} untuk lesson {slug:?} tidak ditemukan"
        ))
    })?;

    let result = sqlx::query("UPDATE lessons SET current_version_id = $1 WHERE slug = $2")
        .bind(version_id)
        .bind(slug)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(IngestError::NotFound(format!(
            "lesson {slug:?} tidak ditemukan"
        )));
    }
    Ok(())
}
