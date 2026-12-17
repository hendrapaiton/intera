use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use intera::auth::{AuthError, Csrf, LoginRateLimiter, authenticate, login, register};
use intera::web;
use intera::{AppConfig, AppState};
use sqlx::PgPool;
use tower::ServiceExt;

const EMAIL: &str = "budi@contoh.id";
const PASSWORD: &str = "rahasia-kuat-12";

fn config() -> AppConfig {
    AppConfig {
        database_url: "postgres://intera:intera@localhost:5432/intera_test".to_string(),
        port: 3000,
        content_dir: PathBuf::from("content"),
        assets_dir: PathBuf::from("web/dist"),
        cookie_secure: false,
    }
}

fn app(pool: PgPool) -> axum::Router {
    web::router(AppState::new(pool, config()))
}

fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|c| {
            let pair = c.split(';').next()?.trim();
            let (k, v) = pair.split_once('=')?;
            (k == name).then(|| v.to_string())
        })
        .next()
}

fn form_request(uri: &str, body: &str, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/x-www-form-urlencoded");
    if let Some(c) = cookie {
        builder = builder.header("cookie", c);
    }
    builder.body(Body::from(body.to_string())).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn register_then_login_then_authenticate(pool: PgPool) {
    let user = register(&pool, EMAIL, PASSWORD, "Budi")
        .await
        .expect("register");
    assert_eq!(user.email, EMAIL);
    assert_eq!(user.display_name, "Budi");

    let session = login(&pool, EMAIL, PASSWORD)
        .await
        .expect("login dengan kredensial benar");
    assert!(!session.token.is_empty(), "token sesi diterbitkan");

    let (auth_user, auth_session) = authenticate(&pool, &session.token)
        .await
        .expect("token sesi valid");
    assert_eq!(auth_user.id, user.id);
    assert_eq!(auth_session.user_id, user.id);
    assert!(authenticate(&pool, "token-ngawur").await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn register_rejects_weak_password_and_bad_email(pool: PgPool) {
    let err = register(&pool, EMAIL, "pendek", "Budi").await.unwrap_err();
    assert!(matches!(err, AuthError::WeakPassword), "dapat {err:?}");

    let err = register(&pool, "bukan-email", PASSWORD, "Budi")
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::InvalidEmail), "dapat {err:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn register_rejects_duplicate_email(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let err = register(&pool, EMAIL, PASSWORD, "Budi Lain")
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::EmailTaken), "dapat {err:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_rejects_wrong_password_and_unknown_email(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let err = login(&pool, EMAIL, "salah-total-123").await.unwrap_err();
    assert!(
        matches!(err, AuthError::InvalidCredentials),
        "dapat {err:?}"
    );
    let err = login(&pool, "tidakada@contoh.id", PASSWORD)
        .await
        .unwrap_err();
    assert!(
        matches!(err, AuthError::InvalidCredentials),
        "dapat {err:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn authenticate_rejects_expired_session(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let session = login(&pool, EMAIL, PASSWORD).await.unwrap();
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 day'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(authenticate(&pool, &session.token).await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn csrf_verify_matches_session_token(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let session = login(&pool, EMAIL, PASSWORD).await.unwrap();
    assert!(Csrf::verify(&session, &session.csrf_token));
    assert!(!Csrf::verify(&session, "token-palsu"));
    let t1 = Csrf::issue();
    let t2 = Csrf::issue();
    assert_ne!(t1, t2);
    assert!(Csrf::verify_double_submit(&t1, &t1));
    assert!(!Csrf::verify_double_submit(&t1, &t2));
}

#[test]
fn rate_limiter_blocks_after_five_failures() {
    let limiter = LoginRateLimiter::new();
    for _ in 0..5 {
        assert!(limiter.check("1.2.3.4", EMAIL));
        limiter.record_failure("1.2.3.4", EMAIL);
    }
    assert!(!limiter.check("1.2.3.4", EMAIL), "upaya ke-6 diblokir");
    assert!(limiter.check("5.6.7.8", EMAIL), "IP lain tidak terpengaruh");
    limiter.record_success("1.2.3.4", EMAIL);
    assert!(limiter.check("1.2.3.4", EMAIL), "sukses me-reset hitungan");
}

#[sqlx::test(migrations = "./migrations")]
async fn router_login_page_sets_csrf_cookie_and_field(pool: PgPool) {
    let response = app(pool)
        .oneshot(
            Request::builder()
                .uri("/login")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = cookie_value(response.headers(), "intera_csrf").expect("cookie CSRF");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(
        body.contains(&format!("name=\"csrf_token\" value=\"{cookie}\"")),
        "hidden field = cookie CSRF; body: {body}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn router_login_without_valid_csrf_is_403(pool: PgPool) {
    let a = app(pool);
    // Tanpa cookie/field sama sekali.
    let req = form_request(
        "/login",
        &format!("email={EMAIL}&password={PASSWORD}"),
        None,
    );
    let res = a.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // Cookie dan field tidak cocok.
    let req = form_request(
        "/login",
        &format!("email={EMAIL}&password={PASSWORD}&csrf_token=xyz"),
        Some("intera_csrf=abc"),
    );
    let res = a.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "./migrations")]
async fn router_register_and_login_set_session_cookie(pool: PgPool) {
    let a = app(pool.clone());
    let csrf = Csrf::issue();
    let req = form_request(
        "/register",
        &format!("email={EMAIL}&password={PASSWORD}&display_name=Budi&csrf_token={csrf}"),
        Some(&format!("intera_csrf={csrf}")),
    );
    let res = a.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER, "register -> 303");
    let session_cookie = cookie_value(res.headers(), "intera_session").expect("cookie sesi");
    assert!(
        res.headers()
            .get_all("set-cookie")
            .iter()
            .any(|v| v.to_str().unwrap_or_default().contains("HttpOnly")),
        "cookie sesi HttpOnly"
    );

    // Login eksplisit setelah register.
    let csrf2 = Csrf::issue();
    let req = form_request(
        "/login",
        &format!("email={EMAIL}&password={PASSWORD}&csrf_token={csrf2}"),
        Some(&format!("intera_csrf={csrf2}")),
    );
    let res = a.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER, "login -> 303");
    let token2 = cookie_value(res.headers(), "intera_session").expect("cookie sesi login");
    assert_ne!(token2, session_cookie, "sesi dirotasi saat login");
    assert!(authenticate(&pool, &token2).await.is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn router_rate_limits_repeated_failed_logins(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let a = app(pool);
    let csrf = Csrf::issue();
    let cookie = format!("intera_csrf={csrf}");
    for attempt in 1..=5 {
        let req = form_request(
            "/login",
            &format!("email={EMAIL}&password=salah-total-123&csrf_token={csrf}"),
            Some(&cookie),
        );
        let res = a.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "gagal ke-{attempt}");
    }
    // Upaya ke-6 dengan kata sandi BENAR pun diblokir.
    let req = form_request(
        "/login",
        &format!("email={EMAIL}&password={PASSWORD}&csrf_token={csrf}"),
        Some(&cookie),
    );
    let res = a.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrations = "./migrations")]
async fn router_logout_requires_post_and_valid_session(pool: PgPool) {
    register(&pool, EMAIL, PASSWORD, "Budi").await.unwrap();
    let session = login(&pool, EMAIL, PASSWORD).await.unwrap();
    let a = app(pool.clone());

    // GET /logout tidak ada rute -> 405.
    let res = a
        .clone()
        .oneshot(
            Request::builder()
                .uri("/logout")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);

    // POST /logout dengan CSRF sesi yang benar -> sesi terhapus.
    let req = form_request(
        "/logout",
        &format!("csrf_token={}", session.csrf_token),
        Some(&format!("intera_session={}", session.token)),
    );
    let res = a.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert!(authenticate(&pool, &session.token).await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn router_login_page_contains_fields(pool: PgPool) {
    let response = app(pool)
        .oneshot(
            Request::builder()
                .uri("/register")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();
    for needle in [
        "name=\"email\"",
        "name=\"password\"",
        "name=\"display_name\"",
    ] {
        assert!(body.contains(needle), "form register memuat {needle}");
    }
}
