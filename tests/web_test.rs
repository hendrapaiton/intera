use std::fs;
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use intera::content::{ManifestQuestion, publish};
use intera::db::is_lesson_complete;
use intera::web;
use intera::web::dto::{quiz_props, svg_explorer_props};
use intera::{AppConfig, AppState, auth};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

struct Fixture {
    pool: PgPool,
    root: PathBuf,
    app: axum::Router,
    session_token: String,
    csrf_cookie: String,
    version_id: Uuid,
    lesson_id: Uuid,
    sha: String,
}

fn auth_req(fx: &Fixture, uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(
            "cookie",
            format!(
                "intera_session={}; intera_csrf={}",
                fx.session_token, fx.csrf_cookie
            ),
        )
        .body(Body::empty())
        .unwrap()
}

async fn body_string(res: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn catalog_without_session_redirects_to_login(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx
        .app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers()["location"], "/login");

    let res = fx
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/lessons/femur")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers()["location"], "/login");
}

async fn setup(pool: PgPool) -> Fixture {
    let root = std::env::temp_dir().join(format!("intera-web-test-{}", Uuid::new_v4()));
    let source = root.join("femur");
    fs::create_dir_all(&source).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/femur");
    fs::copy(fixtures.join("manifest.json"), source.join("manifest.json")).unwrap();
    fs::copy(fixtures.join("lesson.html"), source.join("lesson.html")).unwrap();
    let content_dir = root.join("content");

    let outcome = publish(&pool, &content_dir, &source)
        .await
        .expect("publish fixture femur");
    let (lesson_id, version_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT l.id, v.id FROM lessons l JOIN content_versions v ON v.id = l.current_version_id WHERE l.slug = 'femur'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    auth::register(&pool, "siswa@contoh.id", "rahasia-kuat-12", "Siswa")
        .await
        .unwrap();
    let session = auth::login(&pool, "siswa@contoh.id", "rahasia-kuat-12")
        .await
        .unwrap();

    let config = AppConfig {
        database_url: "postgres://intera:intera@localhost:5432/intera_test".to_string(),
        port: 3000,
        content_dir: content_dir.clone(),
        assets_dir: root.join("web/dist"),
        cookie_secure: false,
    };
    let app = web::router(AppState::new(pool.clone(), config));
    Fixture {
        pool,
        root,
        app,
        session_token: session.token,
        csrf_cookie: session.csrf_token,
        version_id,
        lesson_id,
        sha: outcome.content_sha256,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn lesson_page_ok_no_answer_leak_and_csp(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx
        .app
        .clone()
        .oneshot(auth_req(&fx, "/lessons/femur"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let csp = res.headers()["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'self'"), "CSP: {csp}");
    assert!(csp.contains("script-src 'self'"), "CSP: {csp}");
    assert!(
        csp.contains("style-src 'self' 'unsafe-inline'"),
        "CSP: {csp}"
    );
    assert_eq!(res.headers()["etag"], format!("\"{}\"", fx.sha));
    assert!(
        res.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("private"),
        "lesson private"
    );

    let body = body_string(res).await;
    assert!(body.contains("data-part-id=\"femur\""), "part femur ada");
    assert!(body.contains("Caput femoris"), "fallback label part ada");
    assert!(
        body.contains("data-island=\"svg-explorer\""),
        "container svg-explorer"
    );
    assert!(
        body.contains("data-island=\"quiz-island\""),
        "container quiz-island"
    );
    // Review Focus #2: kunci jawaban TIDAK boleh ada sebelum attempt.
    assert!(
        !body.contains("correct_option_id"),
        "correct_option_id bocor!"
    );
    assert!(!body.contains("correct_part_id"), "correct_part_id bocor!");
    assert!(
        !body.contains("membentang dari panggul sampai lutut."),
        "teks explanation bocor!"
    );
    assert!(
        !body.to_lowercase().contains("<script"),
        "tidak ada script dari konten"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn lesson_page_if_none_match_returns_304(pool: PgPool) {
    let fx = setup(pool).await;
    let req = Request::builder()
        .uri("/lessons/femur")
        .header("cookie", format!("intera_session={}", fx.session_token))
        .header("if-none-match", format!("\"{}\"", fx.sha))
        .body(Body::empty())
        .unwrap();
    let res = fx.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
}

#[sqlx::test(migrations = "./migrations")]
async fn lesson_unknown_slug_is_404(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx
        .app
        .clone()
        .oneshot(auth_req(&fx, "/lessons/humerus"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn catalog_lists_femur_and_filters_by_query(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx.app.clone().oneshot(auth_req(&fx, "/")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = body_string(res).await;
    assert!(body.contains("/lessons/femur"), "kartu femur di katalog");
    assert!(body.contains("Belum selesai"), "status awal belum selesai");

    let res = fx
        .app
        .clone()
        .oneshot(auth_req(&fx, "/?q=fem"))
        .await
        .unwrap();
    let body = body_string(res).await;
    assert!(body.contains("/lessons/femur"), "?q=fem memuat femur");

    let res = fx
        .app
        .clone()
        .oneshot(auth_req(&fx, "/?q=zzz"))
        .await
        .unwrap();
    let body = body_string(res).await;
    assert!(
        !body.contains("/lessons/femur"),
        "?q=zzz tidak memuat femur"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn completed_lesson_shows_selesai_in_catalog(pool: PgPool) {
    let fx = setup(pool).await;
    assert!(
        !is_lesson_complete(&fx.pool, fx.lesson_id, fx.lesson_id, fx.version_id)
            .await
            .unwrap_or(false),
        "prasyarat: belum selesai (user_id sengaja lesson_id, tidak ada progres)"
    );
    // Selesaikan secara nyata: catat semua part + jawab benar semua soal.
    let user_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'siswa@contoh.id'")
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    for part_id in [
        "femur",
        "caput-femoris",
        "trochanter-major",
        "condylus-medialis",
        "condylus-lateralis",
    ] {
        sqlx::query("INSERT INTO lesson_progress (user_id, lesson_id, part_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
            .bind(user_id).bind(fx.lesson_id).bind(part_id)
            .execute(&fx.pool).await.unwrap();
    }
    let questions: Vec<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, kind, correct_option_id, correct_part_id FROM quiz_questions WHERE version_id = $1",
    )
    .bind(fx.version_id)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(questions.len(), 4);
    for (qid, _kind, correct_opt, correct_part) in questions {
        sqlx::query(
            "INSERT INTO quiz_attempts (id, user_id, question_id, selected_option_id, selected_part_id, is_correct) \
             VALUES ($1,$2,$3,$4,$5,true)",
        )
        .bind(Uuid::new_v4()).bind(user_id).bind(qid).bind(correct_opt).bind(correct_part)
        .execute(&fx.pool).await.unwrap();
    }
    assert!(
        is_lesson_complete(&fx.pool, user_id, fx.lesson_id, fx.version_id)
            .await
            .unwrap(),
        "semua part dilihat + semua soal benar = selesai"
    );

    let res = fx.app.clone().oneshot(auth_req(&fx, "/")).await.unwrap();
    let body = body_string(res).await;
    assert!(
        body.contains(">Selesai<"),
        "katalog menandai Selesai: {body}"
    );
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn dto_serialization_never_leaks_answers() {
    let raw = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/femur/manifest.json"),
    )
    .unwrap();
    let m: intera::content::Manifest = serde_json::from_str(&raw).unwrap();
    let quiz_json = serde_json::to_string(&quiz_props(&m, 1)).unwrap();
    assert!(
        quiz_json.contains("lessonSlug"),
        "camelCase lessonSlug: {quiz_json}"
    );
    assert!(
        !quiz_json.contains("correct"),
        "tidak ada correct_* di props: {quiz_json}"
    );
    assert!(
        !quiz_json.contains("explanation"),
        "tidak ada explanation di props"
    );
    let svg_json = serde_json::to_string(&svg_explorer_props(&m, 1)).unwrap();
    assert!(svg_json.contains("caput-femoris"));
    // Setiap pertanyaan publik tidak membawa kunci.
    for q in quiz_props(&m, 1).questions {
        match q.kind.as_str() {
            "multiple_choice" => assert_eq!(q.options.len(), 4),
            "identify_part" => assert!(q.options.is_empty(), "identify tanpa opsi jawaban"),
            other => panic!("kind tak dikenal: {other}"),
        }
    }
    let _ = ManifestQuestion::MultipleChoice {
        id: String::new(),
        prompt: String::new(),
        options: vec![],
        correct_option_id: String::new(),
        explanation: String::new(),
    };
}

#[sqlx::test(migrations = "./migrations")]
async fn lesson_page_includes_bundle_when_manifest_exists(pool: PgPool) {
    let fx = setup(pool).await;
    let vite_dir = fx.root.join("web/dist/islands/.vite");
    fs::create_dir_all(&vite_dir).unwrap();
    fs::write(
        vite_dir.join("manifest.json"),
        r#"{"src/islands/main.tsx":{"file":"main-abc123.js","isEntry":true},"style.css":{"file":"main-abc123.css"}}"#,
    )
    .unwrap();
    let res = fx
        .app
        .clone()
        .oneshot(auth_req(&fx, "/lessons/femur"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = body_string(res).await;
    assert!(
        body.contains("src=\"/assets/islands/main-abc123.js\""),
        "script bundle ber-hash harus dimuat sekali di head: {body}"
    );
    assert!(
        body.contains("href=\"/assets/islands/main-abc123.css\""),
        "stylesheet bundle: {body}"
    );
    let _ = fs::remove_dir_all(&fx.root);
}
