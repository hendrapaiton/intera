use sqlx::PgPool;
use uuid::Uuid;

use crate::config::AppConfig;
use crate::content::Manifest;

/// Membuka pool PostgreSQL dan menjalankan seluruh migrasi tertanam
/// (`migrations/` via `sqlx::migrate!()`).
pub async fn connect(config: &AppConfig) -> Result<PgPool, sqlx::Error> {
    let pool = PgPool::connect(&config.database_url).await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}

/// Satu kartu katalog: lesson dengan versi aktif + status selesai/belum.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogLesson {
    pub slug: String,
    pub title: String,
    pub complete: bool,
}

/// Data halaman lesson dari DB (versi aktif saja).
#[derive(Debug, Clone, PartialEq)]
pub struct LessonPageData {
    pub lesson_id: Uuid,
    pub version_id: Uuid,
    pub version: i32,
    pub title: String,
    pub file_rel_path: String,
    pub content_sha256: String,
    pub manifest: Manifest,
}

/// (part_dilihat, part_total, soal_benar_unik, soal_total) untuk user ini
/// pada versi aktif. Kebenaran dihitung dari attempt tersimpan, bukan
/// klaim klien.
pub async fn lesson_progress_counts(
    pool: &PgPool,
    user_id: Uuid,
    lesson_id: Uuid,
    version_id: Uuid,
) -> Result<(i64, i64, i64, i64), sqlx::Error> {
    let parts_total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM parts WHERE version_id = $1")
        .bind(version_id)
        .fetch_one(pool)
        .await?;
    let parts_viewed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM parts p WHERE p.version_id = $1 AND EXISTS \
         (SELECT 1 FROM lesson_progress lp \
          WHERE lp.user_id = $2 AND lp.lesson_id = $3 AND lp.part_id = p.part_id)",
    )
    .bind(version_id)
    .bind(user_id)
    .bind(lesson_id)
    .fetch_one(pool)
    .await?;
    let quiz_total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM quiz_questions WHERE version_id = $1")
            .bind(version_id)
            .fetch_one(pool)
            .await?;
    let quiz_correct: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT q.id) FROM quiz_questions q \
         JOIN quiz_attempts a ON a.question_id = q.id \
         WHERE q.version_id = $1 AND a.user_id = $2 AND a.is_correct",
    )
    .bind(version_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok((parts_viewed, parts_total, quiz_correct, quiz_total))
}

/// Lesson selesai = semua part versi aktif pernah dilihat DAN setiap soal
/// pernah benar minimal sekali.
pub async fn is_lesson_complete(
    pool: &PgPool,
    user_id: Uuid,
    lesson_id: Uuid,
    version_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let (viewed, total, correct, quiz_total) =
        lesson_progress_counts(pool, user_id, lesson_id, version_id).await?;
    Ok(total > 0 && viewed == total && correct == quiz_total)
}

/// Katalog lesson berversi aktif, difilter `q` (ILIKE pada judul/slug).
pub async fn list_catalog(
    pool: &PgPool,
    user_id: Uuid,
    q: &str,
) -> Result<Vec<CatalogLesson>, sqlx::Error> {
    let rows: Vec<(Uuid, String, String, Uuid)> = sqlx::query_as(
        "SELECT l.id, l.slug, l.title, l.current_version_id FROM lessons l \
         WHERE l.current_version_id IS NOT NULL \
           AND (l.title ILIKE '%' || $1 || '%' OR l.slug ILIKE '%' || $1 || '%') \
         ORDER BY l.sort_order, l.title",
    )
    .bind(q)
    .fetch_all(pool)
    .await?;
    let mut lessons = Vec::with_capacity(rows.len());
    for (lesson_id, slug, title, version_id) in rows {
        let complete = is_lesson_complete(pool, user_id, lesson_id, version_id).await?;
        lessons.push(CatalogLesson {
            slug,
            title,
            complete,
        });
    }
    Ok(lessons)
}

/// Lesson versi aktif berdasarkan slug; `None` bila slug tak ada atau
/// belum ada versi aktif.
pub async fn get_lesson_page(
    pool: &PgPool,
    slug: &str,
) -> Result<Option<LessonPageData>, sqlx::Error> {
    let row: Option<(Uuid, Uuid, i32, String, String, serde_json::Value)> = sqlx::query_as(
        "SELECT l.id, v.id, v.version, v.file_rel_path, v.content_sha256, v.manifest_json \
         FROM lessons l JOIN content_versions v ON v.id = l.current_version_id \
         WHERE l.slug = $1",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?;
    let Some((lesson_id, version_id, version, file_rel_path, content_sha256, manifest_json)) = row
    else {
        return Ok(None);
    };
    let manifest: Manifest =
        serde_json::from_value(manifest_json).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    Ok(Some(LessonPageData {
        lesson_id,
        version_id,
        version,
        title: manifest.title.clone(),
        file_rel_path,
        content_sha256,
        manifest,
    }))
}
