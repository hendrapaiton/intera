//! Router Axum. Saat ini: `/healthz` + endpoint auth form-encoded
//! (login/register/logout dengan CSRF). Task berikutnya memperluas file
//! ini (halaman SSR, API, static assets, middleware keamanan).

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use serde::Deserialize;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::auth::{
    AuthError, AuthUser, Csrf, Session, authenticate, cookie_value, delete_other_sessions,
    delete_session, hash_token, login, register,
};
use crate::content::{ManifestQuestion, sanitize_fragment};
use crate::db;
use crate::{AppConfig, AppState};

pub mod api;
pub mod dto;
pub mod pages;

const CSP_HEADER: &str = "default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'; style-src 'self' 'unsafe-inline'";

async fn apply_csp(mut res: Response) -> Response {
    res.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP_HEADER),
    );
    res
}

pub fn router(state: AppState) -> Router {
    let assets = Router::new().fallback_service(
        tower::ServiceBuilder::new()
            .layer(SetResponseHeaderLayer::overriding(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ))
            .service(tower_http::services::ServeDir::new(
                state.config.assets_dir.join("islands"),
            )),
    );
    Router::new()
        .route("/healthz", get(healthz))
        .route("/login", get(login_page).post(login_submit))
        .route("/register", get(register_page).post(register_submit))
        .route("/logout", post(logout_submit))
        .route("/", get(catalog))
        .route("/lessons/{slug}", get(lesson))
        .route("/api/progress/parts", post(api::record_part))
        .route("/api/quiz/attempts", post(api::submit_attempt))
        .route("/api/me/progress", get(api::me_progress))
        .nest_service("/assets/islands", assets)
        .with_state(state)
        .layer(axum::middleware::map_response(apply_csp))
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

/// Resolve bundle island melalui manifest Vite di
/// `<ASSETS_DIR>/islands/.vite/manifest.json` (entri `main.tsx` +
/// berkas CSS-nya). Tanpa manifest (dev tanpa build) -> tanpa tag,
/// layout tetap valid dengan fallback SSR.
fn island_assets(config: &AppConfig) -> pages::AssetTags {
    let manifest_path = config.assets_dir.join("islands/.vite/manifest.json");
    let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
        return pages::AssetTags::default();
    };
    let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return pages::AssetTags::default();
    };
    let Some(entries) = manifest.as_object() else {
        return pages::AssetTags::default();
    };
    let entry = entries.get("src/islands/main.tsx").or_else(|| {
        entries
            .values()
            .find(|v| v.get("isEntry").and_then(|b| b.as_bool()) == Some(true))
    });
    let Some(entry) = entry else {
        return pages::AssetTags::default();
    };
    let file = entry.get("file").and_then(|f| f.as_str());
    let css = entry
        .get("css")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.as_str())
        .or_else(|| {
            entries.values().find_map(|v| {
                let f = v.get("file")?.as_str()?;
                f.ends_with(".css").then_some(f)
            })
        });
    pages::AssetTags {
        script_src: file.map(|f| format!("/assets/islands/{f}")),
        style_href: css.map(|f| format!("/assets/islands/{f}")),
    }
}

async fn login_page(State(state): State<AppState>) -> Response {
    let token = Csrf::issue();
    let body = pages::login_page(&token, &island_assets(&state.config));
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
    let body = pages::register_page(&token, &island_assets(&state.config));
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

fn redirect_login() -> Response {
    Redirect::to("/login").into_response()
}

async fn session_from(state: &AppState, headers: &HeaderMap) -> Option<(AuthUser, Session)> {
    let token = request_cookie(headers, "intera_session")?;
    authenticate(&state.pool, token).await
}

#[derive(Debug, Deserialize)]
struct CatalogQuery {
    q: Option<String>,
}

async fn catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CatalogQuery>,
) -> Response {
    let Some((user, _session)) = session_from(&state, &headers).await else {
        return redirect_login();
    };
    let q = query.q.as_deref().unwrap_or_default();
    match db::list_catalog(&state.pool, user.id, q).await {
        Ok(lessons) => (
            [(header::CACHE_CONTROL, "private, max-age=0, must-revalidate")],
            Html(pages::catalog_page(
                q,
                &lessons,
                &island_assets(&state.config),
            )),
        )
            .into_response(),
        Err(e) => text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}")),
    }
}

async fn lesson(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Response {
    let Some((user, _session)) = session_from(&state, &headers).await else {
        return redirect_login();
    };
    let data = match db::get_lesson_page(&state.pool, &slug).await {
        Ok(Some(d)) => d,
        Ok(None) => return text_response(StatusCode::NOT_FOUND, "Lesson tidak ditemukan."),
        Err(e) => return text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}")),
    };

    let etag = format!("\"{}\"", data.content_sha256);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(etag.as_str())
    {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .body(axum::body::Body::empty())
            .unwrap();
    }

    let fragment_path = state
        .config
        .content_dir
        .join(&data.file_rel_path)
        .join("lesson.html");
    let fragment_raw = match tokio::fs::read_to_string(&fragment_path).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "fragmen lesson tidak terbaca ({}): {e}",
                fragment_path.display()
            );
            return text_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Fragmen lesson tidak tersedia.",
            );
        }
    };
    // Sanitasi ulang saat baca (defense in depth).
    let fragment = sanitize_fragment(&fragment_raw);

    let (parts_viewed, parts_total, quiz_correct, quiz_total) =
        match db::lesson_progress_counts(&state.pool, user.id, data.lesson_id, data.version_id)
            .await
        {
            Ok(c) => c,
            Err(e) => {
                return text_response(StatusCode::INTERNAL_SERVER_ERROR, &format!("error: {e}"));
            }
        };

    let svg_json = serde_json::to_string(&dto::svg_explorer_props(&data.manifest, data.version))
        .unwrap_or_else(|_| "{}".to_string());
    let quiz_json = serde_json::to_string(&dto::quiz_props(&data.manifest, data.version))
        .unwrap_or_else(|_| "{}".to_string());
    let prompts: Vec<String> = data
        .manifest
        .quiz
        .iter()
        .map(|q| match q {
            ManifestQuestion::MultipleChoice { prompt, .. } => prompt.clone(),
            ManifestQuestion::IdentifyPart { prompt, .. } => prompt.clone(),
        })
        .collect();
    let logout_csrf = request_cookie(&headers, "intera_csrf").unwrap_or_default();

    let body = pages::lesson_page(
        &data.title,
        &data.manifest.objectives,
        parts_viewed,
        parts_total,
        quiz_correct,
        quiz_total,
        logout_csrf,
        &fragment,
        &svg_json,
        &quiz_json,
        &data.manifest.parts,
        &prompts,
        &island_assets(&state.config),
    );
    let mut res = Html(body).into_response();
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=0, must-revalidate"),
    );
    res.headers_mut()
        .insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    res
}
