use std::fs;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use intera::content::publish;
use intera::web;
use intera::{AppConfig, AppState, auth};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

struct Fx {
    pool: PgPool,
    root: PathBuf,
    app: axum::Router,
    token: String,
    user_id: Uuid,
    lesson_id: Uuid,
}

async fn setup(pool: PgPool) -> Fx {
    let root = std::env::temp_dir().join(format!("intera-api-test-{}", Uuid::new_v4()));
    let source = copy_fixture(&root, "one");
    let content_dir = root.join("content");
    publish(&pool, &content_dir, &source)
        .await
        .expect("publish femur");

    let user = auth::register(&pool, "siswa@contoh.id", "rahasia-kuat-12", "Siswa")
        .await
        .unwrap();
    let session = auth::login(&pool, "siswa@contoh.id", "rahasia-kuat-12")
        .await
        .unwrap();
    let lesson_id: Uuid = sqlx::query_scalar("SELECT id FROM lessons WHERE slug = 'femur'")
        .fetch_one(&pool)
        .await
        .unwrap();

    let config = AppConfig {
        database_url: "postgres://intera:intera@localhost:5432/intera_test".to_string(),
        port: 3000,
        content_dir: content_dir.clone(),
        assets_dir: root.join("web/dist"),
        cookie_secure: false,
    };
    Fx {
        pool: pool.clone(),
        root,
        app: web::router(AppState::new(pool, config)),
        token: session.token,
        user_id: user.id,
        lesson_id,
    }
}

fn copy_fixture(root: &Path, tag: &str) -> PathBuf {
    let source = root.join(tag).join("femur");
    fs::create_dir_all(&source).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/femur");
    fs::copy(fixtures.join("manifest.json"), source.join("manifest.json")).unwrap();
    fs::copy(fixtures.join("lesson.html"), source.join("lesson.html")).unwrap();
    source
}

fn api_req(
    fx: &Fx,
    method: &str,
    uri: &str,
    body: Option<&str>,
    with_header: bool,
    with_session: bool,
) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri);
    if with_header {
        b = b.header("intera-client", "1");
    }
    if with_session {
        b = b.header("cookie", format!("intera_session={}", fx.token));
    }
    if let Some(body) = body {
        b = b.header("content-type", "application/json");
        b.body(Body::from(body.to_string())).unwrap()
    } else {
        b.body(Body::empty()).unwrap()
    }
}

async fn send(fx: &Fx, req: Request<Body>) -> (StatusCode, String) {
    let res = fx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

fn record_body(part: &str) -> String {
    // Kontrak wire camelCase (serde rename_all pada DTO).
    format!(r#"{{"lessonSlug":"femur","partId":"{part}"}}"#)
}

async fn record_part(fx: &Fx, part: &str) -> (StatusCode, String) {
    send(
        fx,
        api_req(
            fx,
            "POST",
            "/api/progress/parts",
            Some(&record_body(part)),
            true,
            true,
        ),
    )
    .await
}

async fn attempt(fx: &Fx, body: &str) -> (StatusCode, serde_json::Value) {
    let (status, text) = send(
        fx,
        api_req(fx, "POST", "/api/quiz/attempts", Some(body), true, true),
    )
    .await;
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    (status, json)
}

#[sqlx::test(migrations = "./migrations")]
async fn api_requires_custom_header_and_session(pool: PgPool) {
    let fx = setup(pool).await;
    // Tanpa header kustom (dengan sesi) -> 403.
    let (status, body) = send(
        &fx,
        api_req(
            &fx,
            "POST",
            "/api/progress/parts",
            Some(&record_body("femur")),
            false,
            true,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "body: {body}");
    // Dengan header, tanpa sesi -> 401 JSON unauthorized.
    let (status, body) = send(
        &fx,
        api_req(
            &fx,
            "POST",
            "/api/progress/parts",
            Some(&record_body("femur")),
            true,
            false,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("\"unauthorized\""), "body: {body}");
    assert!(body.contains("\"error\""), "format error JSON: {body}");
    let _ = fs::remove_dir_all(&fx.root);
}

#[sqlx::test(migrations = "./migrations")]
async fn record_part_valid_and_unknown(pool: PgPool) {
    let fx = setup(pool).await;
    let (status, _) = record_part(&fx, "femur").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lesson_progress WHERE user_id = $1 AND lesson_id = $2 AND part_id = 'femur'",
    )
    .bind(fx.user_id)
    .bind(fx.lesson_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);

    // Idempoten: catat ulang tetap 204 dan satu baris.
    let (status, _) = record_part(&fx, "femur").await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body) = record_part(&fx, "ngawur").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "body: {body}");
    let _ = fs::remove_dir_all(&fx.root);
}

#[sqlx::test(migrations = "./migrations")]
async fn attempt_mc_correct_wrong_and_kind_mismatch(pool: PgPool) {
    let fx = setup(pool).await;

    let (status, json) = attempt(&fx, r#"{"questionId":"femur-1","selectedOptionId":"b"}"#).await;
    assert_eq!(status, StatusCode::OK, "json: {json}");
    assert_eq!(json["isCorrect"], true);
    assert!(
        json["explanation"]
            .as_str()
            .unwrap()
            .contains("Femur, tulang paha"),
        "explanation muncul SETELAH attempt tersimpan: {json}"
    );
    assert_eq!(json["lessonComplete"], false);

    let (status, json) = attempt(&fx, r#"{"questionId":"femur-2","selectedOptionId":"a"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["isCorrect"], false);
    assert_eq!(
        json["correctOptionId"], "b",
        "jawaban benar kini dibuka: {json}"
    );

    // identify_part memakai selected_option_id -> 400 INVALID_ATTEMPT.
    let (status, json) = attempt(&fx, r#"{"questionId":"femur-3","selectedOptionId":"b"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "json: {json}");
    assert_eq!(json["error"]["code"], "INVALID_ATTEMPT");

    // Dua-duanya terisi / dua-duanya kosong -> 400.
    let (status, _) = attempt(&fx, r#"{"questionId":"femur-1"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = attempt(
        &fx,
        r#"{"questionId":"femur-1","selectedOptionId":"a","selectedPartId":"femur"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Soal tak dikenal -> 404.
    let (status, _) = attempt(&fx, r#"{"questionId":"hantu-9","selectedOptionId":"a"}"#).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let _ = fs::remove_dir_all(&fx.root);
}

#[sqlx::test(migrations = "./migrations")]
async fn full_flow_completes_lesson(pool: PgPool) {
    let fx = setup(pool).await;
    for part in [
        "femur",
        "caput-femoris",
        "trochanter-major",
        "condylus-medialis",
        "condylus-lateralis",
    ] {
        let (status, _) = record_part(&fx, part).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "catat part {part}");
    }
    let answers = [
        r#"{"questionId":"femur-1","selectedOptionId":"b"}"#,
        r#"{"questionId":"femur-2","selectedOptionId":"b"}"#,
        r#"{"questionId":"femur-3","selectedPartId":"caput-femoris"}"#,
        r#"{"questionId":"femur-4","selectedPartId":"trochanter-major"}"#,
    ];
    let mut last = serde_json::Value::Null;
    for body in answers {
        let (status, json) = attempt(&fx, body).await;
        assert_eq!(status, StatusCode::OK, "attempt {body}: {json}");
        assert_eq!(json["isCorrect"], true);
        last = json;
    }
    assert_eq!(last["lessonComplete"], true, "respons terakhir: {last}");
    let _ = fs::remove_dir_all(&fx.root);
}

#[sqlx::test(migrations = "./migrations")]
async fn progress_after_v2_with_new_part_is_incomplete(pool: PgPool) {
    let fx = setup(pool).await;
    for part in [
        "femur",
        "caput-femoris",
        "trochanter-major",
        "condylus-medialis",
        "condylus-lateralis",
    ] {
        record_part(&fx, part).await;
    }
    for body in [
        r#"{"questionId":"femur-1","selectedOptionId":"b"}"#,
        r#"{"questionId":"femur-2","selectedOptionId":"b"}"#,
        r#"{"questionId":"femur-3","selectedPartId":"caput-femoris"}"#,
        r#"{"questionId":"femur-4","selectedPartId":"trochanter-major"}"#,
    ] {
        attempt(&fx, body).await;
    }

    let (status, text) = send(
        &fx,
        api_req(&fx, "GET", "/api/me/progress", None, true, true),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let progress: serde_json::Value = serde_json::from_str(&text).unwrap();
    let femur = progress
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["lessonSlug"] == "femur")
        .expect("baris femur");
    assert_eq!(femur["complete"], true, "sebelum v2 selesai: {femur}");

    // Terbitkan v2 dengan part baru (fixture modifikasi).
    let source_v2 = copy_fixture(&fx.root, "two");
    let manifest_path = source_v2.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["parts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "collum-femoris", "label": "Collum femoris",
            "description": "Leher femur.", "aliases": ["leher femur"]
        }));
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let html_path = source_v2.join("lesson.html");
    let html = fs::read_to_string(&html_path).unwrap().replace(
        "</svg>",
        "<circle data-part-id=\"collum-femoris\" cx=\"200\" cy=\"120\" r=\"20\"/></svg>",
    );
    fs::write(&html_path, html).unwrap();
    publish(&fx.pool, &fx.root.join("content"), &source_v2)
        .await
        .expect("publish v2");

    let (status, text) = send(
        &fx,
        api_req(&fx, "GET", "/api/me/progress", None, true, true),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let progress: serde_json::Value = serde_json::from_str(&text).unwrap();
    let femur = progress
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["lessonSlug"] == "femur")
        .expect("baris femur v2");
    assert_eq!(femur["partsTotal"], 6);
    assert_eq!(femur["partsViewed"], 5, "progres part lama utuh: {femur}");
    assert_eq!(
        femur["complete"], false,
        "part baru mengintervensi status selesai"
    );
    let _ = fs::remove_dir_all(&fx.root);
}
