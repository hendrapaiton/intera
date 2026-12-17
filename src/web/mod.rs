//! Router Axum. Saat ini: `/healthz` + endpoint auth form-encoded
//! (login/register/logout dengan CSRF). Task berikutnya memperluas file
//! ini (halaman SSR, API, static assets, middleware keamanan).

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use serde::Deserialize;

use crate::auth::{
    AuthError, Csrf, authenticate, cookie_value, delete_other_sessions, delete_session, hash_token,
    login, register,
};
use crate::{AppConfig, AppState};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/login", get(login_page).post(login_submit))
        .route("/register", get(register_page).post(register_submit))
        .route("/logout", post(logout_submit))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

#[derive(Debug, Deserialize)]
struct LoginForm {
    email: String,
    password: String,
    // Opsional agar token yang hilang sampai ke handler sebagai 403,
    // bukan 422 dari extractor form.
    csrf_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RegisterForm {
    email: String,
    password: String,
    display_name: String,
    csrf_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LogoutForm {
    csrf_token: Option<String>,
}

fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn request_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|c| cookie_value(c, name))
}

fn cookie_header(name: &str, value: &str, config: &AppConfig) -> String {
    let secure = if config.cookie_secure { "; Secure" } else { "" };
    format!("{name}={value}; HttpOnly; SameSite=Lax; Path=/{secure}")
}

fn clear_cookie_header(name: &str, config: &AppConfig) -> String {
    let secure = if config.cookie_secure { "; Secure" } else { "" };
    format!("{name}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure}")
}

fn text_response(status: StatusCode, body: &str) -> Response {
    (status, body.to_string()).into_response()
}

fn csrf_forbidden() -> Response {
    text_response(StatusCode::FORBIDDEN, "Token CSRF tidak valid.")
}

/// Pola double-submit untuk form pra-sesi: cookie `intera_csrf` == field.
fn verify_double_submit(headers: &HeaderMap, field_token: &str) -> bool {
    match request_cookie(headers, "intera_csrf") {
        Some(cookie_token) => Csrf::verify_double_submit(cookie_token, field_token),
        None => false,
    }
}

fn auth_page(title: &str, csrf_token: &str, fields: &str, submit_label: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="id"><head><meta charset="utf-8"><title>{title} — Intera</title></head>
<body><h1>{title}</h1>
<form method="post">
<input type="hidden" name="csrf_token" value="{csrf_token}">
{fields}
<button type="submit">{submit_label}</button>
</form></body></html>"#
    )
}

async fn login_page(State(state): State<AppState>) -> Response {
    let token = Csrf::issue();
    let body = auth_page(
        "Masuk",
        &token,
        r#"<label>Email <input type="email" name="email" required></label>
<label>Kata sandi <input type="password" name="password" required></label>"#,
        "Masuk",
    );
    (
        [(
            header::SET_COOKIE,
            cookie_header("intera_csrf", &token, &state.config),
        )],
        Html(body),
    )
        .into_response()
}

async fn register_page(State(state): State<AppState>) -> Response {
    let token = Csrf::issue();
    let body = auth_page(
        "Daftar",
        &token,
        r#"<label>Nama tampilan <input type="text" name="display_name" required></label>
<label>Email <input type="email" name="email" required></label>
<label>Kata sandi (minimal 12 karakter) <input type="password" name="password" required></label>"#,
        "Daftar",
    );
    (
        [(
            header::SET_COOKIE,
            cookie_header("intera_csrf", &token, &state.config),
        )],
        Html(body),
    )
        .into_response()
}

/// Cookie sesi + CSRF baru (rotasi keduanya) setelah login/register sukses.
fn session_cookies(state: &AppState, session: &crate::auth::Session) -> (String, String) {
    (
        cookie_header("intera_session", &session.token, &state.config),
        cookie_header("intera_csrf", &session.csrf_token, &state.config),
    )
}

async fn login_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    if !verify_double_submit(&headers, form.csrf_token.as_deref().unwrap_or_default()) {
        return csrf_forbidden();
    }
    let ip = client_ip(&headers);
    if !state.rate_limiter.check(&ip, &form.email) {
        return text_response(
            StatusCode::TOO_MANY_REQUESTS,
            "Terlalu banyak percobaan masuk. Coba lagi nanti.",
        );
    }
    match login(&state.pool, &form.email, &form.password).await {
        Ok(session) => {
            state.rate_limiter.record_success(&ip, &form.email);
            // Rotasi: sesi lain user ini dihapus, sesi baru dipertahankan.
            if let Err(e) =
                delete_other_sessions(&state.pool, session.user_id, &hash_token(&session.token))
                    .await
            {
                eprintln!("rotasi sesi gagal: {e}");
            }
            let (session_cookie, csrf_cookie) = session_cookies(&state, &session);
            let mut res = Redirect::to("/").into_response();
            res.headers_mut()
                .append(header::SET_COOKIE, session_cookie.parse().unwrap());
            res.headers_mut()
                .append(header::SET_COOKIE, csrf_cookie.parse().unwrap());
            res
        }
        Err(AuthError::InvalidCredentials) => {
            state.rate_limiter.record_failure(&ip, &form.email);
            text_response(StatusCode::UNAUTHORIZED, "Email atau kata sandi salah.")
        }
        Err(e) => text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}")),
    }
}

async fn register_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<RegisterForm>,
) -> Response {
    if !verify_double_submit(&headers, form.csrf_token.as_deref().unwrap_or_default()) {
        return csrf_forbidden();
    }
    match register(&state.pool, &form.email, &form.password, &form.display_name).await {
        Ok(_) => match login(&state.pool, &form.email, &form.password).await {
            Ok(session) => {
                let (session_cookie, csrf_cookie) = session_cookies(&state, &session);
                let mut res = Redirect::to("/").into_response();
                res.headers_mut()
                    .append(header::SET_COOKIE, session_cookie.parse().unwrap());
                res.headers_mut()
                    .append(header::SET_COOKIE, csrf_cookie.parse().unwrap());
                res
            }
            Err(e) => text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}")),
        },
        Err(AuthError::InvalidEmail) => {
            text_response(StatusCode::BAD_REQUEST, "Format email tidak valid.")
        }
        Err(AuthError::WeakPassword) => {
            text_response(StatusCode::BAD_REQUEST, "Kata sandi minimal 12 karakter.")
        }
        Err(AuthError::EmailTaken) => text_response(
            StatusCode::CONFLICT,
            "Email sudah terdaftar. Silakan masuk.",
        ),
        Err(e) => text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}")),
    }
}

async fn logout_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LogoutForm>,
) -> Response {
    let Some(token) = request_cookie(&headers, "intera_session") else {
        return Redirect::to("/login").into_response();
    };
    let Some((_, session)) = authenticate(&state.pool, token).await else {
        return Redirect::to("/login").into_response();
    };
    if !Csrf::verify(&session, form.csrf_token.as_deref().unwrap_or_default()) {
        return csrf_forbidden();
    }
    if let Err(e) = delete_session(&state.pool, &hash_token(token)).await {
        eprintln!("hapus sesi gagal: {e}");
    }
    let mut res = Redirect::to("/login").into_response();
    for name in ["intera_session", "intera_csrf"] {
        res.headers_mut().append(
            header::SET_COOKIE,
            clear_cookie_header(name, &state.config).parse().unwrap(),
        );
    }
    res
}
