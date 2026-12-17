use std::collections::HashSet;
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use intera::web;
use intera::{AppConfig, AppState};
use tower::ServiceExt;

fn test_config() -> AppConfig {
    AppConfig {
        database_url: "postgres://intera:intera@localhost:5432/intera_test".to_string(),
        port: 3000,
        content_dir: PathBuf::from("content"),
        assets_dir: PathBuf::from("web/dist"),
        cookie_secure: false,
    }
}

#[tokio::test]
async fn healthz_returns_ok() {
    let config = test_config();
    let pool = sqlx::PgPool::connect_lazy(&config.database_url).expect("lazy pool");
    let state = AppState::new(pool, config);
    let app = web::router(state);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(&bytes[..], b"ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_applies_and_tables_exist(pool: sqlx::PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public'",
    )
    .fetch_all(&pool)
    .await
    .expect("query tables");
    let tables: HashSet<&str> = tables.iter().map(String::as_str).collect();

    for expected in [
        "users",
        "sessions",
        "courses",
        "lessons",
        "content_versions",
        "parts",
        "quiz_questions",
        "quiz_options",
        "lesson_progress",
        "quiz_attempts",
    ] {
        assert!(tables.contains(expected), "missing table {expected}");
    }
}
