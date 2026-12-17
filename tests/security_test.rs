//! Verifikasi keamanan terpusat (Task 9): CSP persis Global Constraints,
//! tidak ada `<script>` dari konten pada halaman lesson, `GET /logout`
//! ditolak, dan API tanpa header kustom ditolak — sebagai satu gerbang.

use std::fs;
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use intera::content::publish;
use intera::web;
use intera::{AppConfig, AppState, auth};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const EXPECTED_CSP: &str = "default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'; style-src 'self' 'unsafe-inline'";

struct Fx {
    pool: PgPool,
    app: axum::Router,
    token: String,
}

async fn setup(pool: PgPool) -> Fx {
    let root = std::env::temp_dir().join(format!("intera-security-test-{}", Uuid::new_v4()));
    let source = root.join("femur");
    fs::create_dir_all(&source).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/femur");
    fs::copy(fixtures.join("manifest.json"), source.join("manifest.json")).unwrap();
    fs::copy(fixtures.join("lesson.html"), source.join("lesson.html")).unwrap();
    let content_dir = root.join("content");
    publish(&pool, &content_dir, &source)
        .await
        .expect("publish");

    auth::register(&pool, "siswa@contoh.id", "rahasia-kuat-12", "Siswa")
        .await
        .unwrap();
    let session = auth::login(&pool, "siswa@contoh.id", "rahasia-kuat-12")
        .await
        .unwrap();
    let config = AppConfig {
        database_url: "postgres://intera:intera@localhost:5432/intera_test".to_string(),
        port: 3000,
        content_dir,
        assets_dir: root.join("web/dist"),
        cookie_secure: false,
    };
    Fx {
        pool: pool.clone(),
        app: web::router(AppState::new(pool, config)),
        token: session.token,
    }
}

fn authed(fx: &Fx, uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("cookie", format!("intera_session={}", fx.token))
        .body(Body::empty())
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn csp_header_is_exactly_the_constraint(pool: PgPool) {
    let fx = setup(pool).await;
    for uri in ["/login", "/lessons/femur"] {
        let req = if uri == "/login" {
            Request::builder().uri(uri).body(Body::empty()).unwrap()
        } else {
            authed(&fx, uri)
        };
        let res = fx.app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        assert_eq!(
            res.headers()["content-security-policy"].to_str().unwrap(),
            EXPECTED_CSP,
            "CSP {uri} harus persis Global Constraints"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn lesson_page_has_no_script_from_content(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx
        .app
        .clone()
        .oneshot(authed(&fx, "/lessons/femur"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap().to_lowercase();
    assert!(
        !body.contains("<script"),
        "tidak ada <script> sama sekali di halaman lesson (bundle dimuat di Task 7+ hanya bila manifest ada; di test ini tidak ada)"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn get_logout_is_405_and_api_without_header_is_403(pool: PgPool) {
    let fx = setup(pool).await;

    let res = fx
        .app
        .clone()
        .oneshot(authed(&fx, "/logout"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED, "GET /logout");

    let req = Request::builder()
        .method("POST")
        .uri("/api/quiz/attempts")
        .header("cookie", format!("intera_session={}", fx.token))
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"questionId":"femur-1","selectedOptionId":"b"}"#,
        ))
        .unwrap();
    let res = fx.app.clone().oneshot(req).await.unwrap();
    assert_eq!(
        res.status(),
        StatusCode::FORBIDDEN,
        "attempt tanpa header kustom"
    );

    // Dan attempt semacam itu tidak tercatat.
    let attempts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM quiz_attempts")
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(attempts, 0, "tidak ada attempt dari request yang ditolak");
}
