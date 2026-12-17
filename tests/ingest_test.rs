use std::fs;
use std::path::{Path, PathBuf};

use intera::content::{IngestError, publish, rollback};
use sqlx::PgPool;
use uuid::Uuid;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("intera-ingest-test-{tag}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("buat temp root");
    dir
}

/// Salin fixture femur ke `<root>/femur/` (nama dir sumber wajib = slug).
/// Mengembalikan path dir sumber.
fn copy_fixture(root: &Path) -> PathBuf {
    let src_dir = root.join("femur");
    fs::create_dir_all(&src_dir).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/femur");
    fs::copy(
        fixtures.join("manifest.json"),
        src_dir.join("manifest.json"),
    )
    .unwrap();
    fs::copy(fixtures.join("lesson.html"), src_dir.join("lesson.html")).unwrap();
    src_dir
}

async fn lesson_version_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM content_versions")
        .fetch_one(pool)
        .await
        .expect("hitung versi")
}

async fn current_version_id(pool: &PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("SELECT current_version_id FROM lessons WHERE slug = $1")
        .bind(slug)
        .fetch_one(pool)
        .await
        .expect("current_version_id")
}

#[sqlx::test(migrations = "./migrations")]
async fn publish_femur_creates_version_1(pool: PgPool) {
    let root = temp_root("publish");
    let source = copy_fixture(&root);
    let content_dir = root.join("content");

    let outcome = publish(&pool, &content_dir, &source)
        .await
        .expect("publish pertama berhasil");
    assert_eq!(outcome.slug, "femur");
    assert_eq!(outcome.version, 1);
    assert!(!outcome.reused_existing);
    assert_eq!(outcome.content_sha256.len(), 64);

    assert_eq!(lesson_version_count(&pool).await, 1);
    let parts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM parts p JOIN content_versions v ON v.id = p.version_id WHERE v.version = 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(parts, 5);
    let current = current_version_id(&pool, "femur").await;
    let version_id: Uuid = sqlx::query_scalar("SELECT id FROM content_versions WHERE version = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(current, version_id);

    let published =
        fs::read_to_string(content_dir.join("femur/v1/lesson.html")).expect("fragmen terbit ada");
    assert!(published.contains("data-part-id=\"femur\""));
    assert!(!published.to_lowercase().contains("<script"));
    assert!(content_dir.join("femur/v1/manifest.json").exists());

    let _ = fs::remove_dir_all(&root);
}

#[sqlx::test(migrations = "./migrations")]
async fn publish_twice_reuses_existing_version(pool: PgPool) {
    let root = temp_root("reuse");
    let source = copy_fixture(&root);
    let content_dir = root.join("content");

    let first = publish(&pool, &content_dir, &source).await.unwrap();
    let second = publish(&pool, &content_dir, &source).await.unwrap();
    assert!(second.reused_existing);
    assert_eq!(second.version, first.version);
    assert_eq!(second.content_sha256, first.content_sha256);
    assert_eq!(lesson_version_count(&pool).await, 1);
    assert!(!content_dir.join("femur/v2").exists());

    let _ = fs::remove_dir_all(&root);
}

#[sqlx::test(migrations = "./migrations")]
async fn publish_invalid_fixture_writes_nothing(pool: PgPool) {
    let root = temp_root("invalid");
    let content_dir = root.join("content");

    let good_source = copy_fixture(&root.join("good"));
    publish(&pool, &content_dir, &good_source).await.unwrap();
    assert_eq!(lesson_version_count(&pool).await, 1);

    // Fixture kedua: identify_part menunjuk part yang tidak ada.
    let bad_root = root.join("bad");
    let bad_source = copy_fixture(&bad_root);
    let manifest_path = bad_source.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["quiz"][2]["part_id"] = serde_json::Value::String("ngawur".to_string());
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let err = publish(&pool, &content_dir, &bad_source)
        .await
        .expect_err("fixture tidak valid harus ditolak");
    assert!(
        matches!(err, IngestError::InvalidManifest(_)),
        "dapat: {err:?}"
    );
    assert_eq!(
        lesson_version_count(&pool).await,
        1,
        "tidak ada baris versi baru"
    );
    assert!(
        !content_dir.join("femur/v2").exists(),
        "tidak ada direktori v2"
    );

    let _ = fs::remove_dir_all(&root);
}

#[sqlx::test(migrations = "./migrations")]
async fn publish_v2_keeps_progress_and_rollback_restores_pointer(pool: PgPool) {
    let root = temp_root("v2");
    let content_dir = root.join("content");
    let source_v1 = copy_fixture(&root.join("one"));
    let out1 = publish(&pool, &content_dir, &source_v1).await.unwrap();
    assert_eq!(out1.version, 1);

    // Progres part lama sebelum v2 terbit.
    let (user_id, lesson_id) = {
        let lesson_id: Uuid = sqlx::query_scalar("SELECT id FROM lessons WHERE slug = 'femur'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let user_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, 'a@b.c', 'x', 'A')",
        )
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO lesson_progress (user_id, lesson_id, part_id) VALUES ($1, $2, 'femur')",
        )
        .bind(user_id)
        .bind(lesson_id)
        .execute(&pool)
        .await
        .unwrap();
        (user_id, lesson_id)
    };

    // v2: tambah part baru di manifest + elemen SVG baru.
    let source_v2 = copy_fixture(&root.join("two"));
    let manifest_path = source_v2.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["parts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "collum-femoris",
            "label": "Collum femoris",
            "description": "Leher femur antara caput dan corpus.",
            "aliases": ["leher femur"]
        }));
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let html_path = source_v2.join("lesson.html");
    let html = fs::read_to_string(&html_path).unwrap();
    let html = html.replace(
        "</svg>",
        "<circle data-part-id=\"collum-femoris\" cx=\"200\" cy=\"120\" r=\"20\"/></svg>",
    );
    fs::write(&html_path, html).unwrap();

    let out2 = publish(&pool, &content_dir, &source_v2).await.unwrap();
    assert_eq!(out2.version, 2);
    assert!(!out2.reused_existing);

    let survived: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lesson_progress WHERE user_id = $1 AND lesson_id = $2 AND part_id = 'femur'",
    )
    .bind(user_id)
    .bind(lesson_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(survived, 1, "progres part lama bertahan lintas versi");

    rollback(&pool, "femur", 1).await.expect("rollback ke v1");
    let v1_id: Uuid = sqlx::query_scalar("SELECT id FROM content_versions WHERE version = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(current_version_id(&pool, "femur").await, v1_id);

    let _ = fs::remove_dir_all(&root);
}

#[sqlx::test(migrations = "./migrations")]
async fn rollback_unknown_version_fails(pool: PgPool) {
    let root = temp_root("rollback-missing");
    let source = copy_fixture(&root);
    let content_dir = root.join("content");
    publish(&pool, &content_dir, &source).await.unwrap();

    let err = rollback(&pool, "femur", 99)
        .await
        .expect_err("versi 99 tidak ada");
    assert!(!matches!(err, IngestError::Database(_)), "dapat: {err:?}");

    let _ = fs::remove_dir_all(&root);
}
