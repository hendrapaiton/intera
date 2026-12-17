//! Autentikasi: password Argon2, sesi DB (token acak 32 byte base64url di
//! cookie `intera_session`, hash SHA-256-nya di `sessions.id`, kedaluwarsa
//! 30 hari), extractor `AuthUser`, CSRF per sesi, dan rate-limit login.

pub mod csrf;
pub mod rate_limit;

pub use csrf::{Csrf, hash_token};
pub use rate_limit::LoginRateLimiter;

use argon2::password_hash::{PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Argon2, PasswordHash};
use axum::extract::FromRequestParts;
use axum::http::{StatusCode, request::Parts};
use axum::response::{IntoResponse, Response};
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;

#[derive(Debug, Clone, PartialEq)]
pub struct AuthUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
}

/// Sesi aktif. `token` dan `csrf_token` adalah nilai raw yang hanya hidup
/// di cookie saat login; hasil `authenticate` mengosongkan `csrf_token`
/// (raw-nya tidak disimpan di mana pun selain cookie klien) dan mengisi
/// `csrf_token_hash` dari DB untuk verifikasi form terautentikasi.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub token: String,
    pub csrf_token: String,
    pub csrf_token_hash: String,
    pub user_id: Uuid,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AuthError {
    #[error("format email tidak valid")]
    InvalidEmail,
    #[error("kata sandi minimal 12 karakter")]
    WeakPassword,
    #[error("email sudah terdaftar")]
    EmailTaken,
    #[error("email atau kata sandi salah")]
    InvalidCredentials,
    #[error("kesalahan internal: {0}")]
    Internal(String),
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn valid_email(email: &str) -> bool {
    if email.is_empty() || email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
}

pub fn hash_password(password: &str) -> Result<String, AuthError> {
    use argon2::password_hash::rand_core::OsRng;
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Internal(format!("hash kata sandi: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Registrasi publik. Password minimal 12 karakter; email dinormalisasi
/// (trim + lowercase) untuk pencarian dan keunikan.
pub async fn register(
    pool: &PgPool,
    email: &str,
    password: &str,
    display_name: &str,
) -> Result<AuthUser, AuthError> {
    let email = normalize_email(email);
    if !valid_email(&email) {
        return Err(AuthError::InvalidEmail);
    }
    if password.chars().count() < 12 {
        return Err(AuthError::WeakPassword);
    }
    let taken: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    if taken.is_some() {
        return Err(AuthError::EmailTaken);
    }
    let display_name = {
        let trimmed = display_name.trim();
        if trimmed.is_empty() {
            email.split('@').next().unwrap_or(&email).to_string()
        } else {
            trimmed.to_string()
        }
    };
    let id = Uuid::new_v4();
    let password_hash = hash_password(password)?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(&email)
    .bind(&password_hash)
    .bind(&display_name)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(AuthUser {
        id,
        email,
        display_name,
    })
}

/// Login: verifikasi kredensial lalu buat sesi baru. Rotasi sesi lama
/// dilakukan pemanggil (handler) lewat [`delete_other_sessions`].
/// Email tak dikenal dan kata sandi salah sama-sama `InvalidCredentials`.
pub async fn login(pool: &PgPool, email: &str, password: &str) -> Result<Session, AuthError> {
    let email = normalize_email(email);
    let row = sqlx::query("SELECT id, password_hash FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or(AuthError::InvalidCredentials)?;
    let user_id: Uuid = row.get("id");
    let password_hash: String = row.get("password_hash");
    if !verify_password(password, &password_hash) {
        return Err(AuthError::InvalidCredentials);
    }
    create_session(pool, user_id).await
}

async fn create_session(pool: &PgPool, user_id: Uuid) -> Result<Session, AuthError> {
    let token = csrf::random_token();
    let csrf_token = csrf::random_token();
    let csrf_token_hash = csrf::hash_token(&csrf_token);
    let expires_at = OffsetDateTime::now_utc() + Duration::days(30);
    sqlx::query(
        "INSERT INTO sessions (id, user_id, csrf_token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(csrf::hash_token(&token))
    .bind(user_id)
    .bind(&csrf_token_hash)
    .bind(expires_at)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(Session {
        token,
        csrf_token,
        csrf_token_hash,
        user_id,
    })
}

/// Validasi token sesi raw terhadap DB; kedaluwarsa ditolak.
pub async fn authenticate(pool: &PgPool, token: &str) -> Option<(AuthUser, Session)> {
    if token.is_empty() {
        return None;
    }
    let row = sqlx::query(
        "SELECT u.id AS user_id, u.email, u.display_name, s.csrf_token_hash, s.expires_at \
         FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.id = $1",
    )
    .bind(csrf::hash_token(token))
    .fetch_optional(pool)
    .await
    .ok()??;
    let expires_at: OffsetDateTime = row.get("expires_at");
    if expires_at <= OffsetDateTime::now_utc() {
        return None;
    }
    let user_id: Uuid = row.get("user_id");
    Some((
        AuthUser {
            id: user_id,
            email: row.get("email"),
            display_name: row.get("display_name"),
        },
        Session {
            token: token.to_string(),
            csrf_token: String::new(),
            csrf_token_hash: row.get("csrf_token_hash"),
            user_id,
        },
    ))
}

pub async fn delete_session(pool: &PgPool, token_hash: &str) -> Result<(), AuthError> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(token_hash)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn delete_user_sessions(pool: &PgPool, user_id: Uuid) -> Result<(), AuthError> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Rotasi pasca-login: hapus semua sesi user kecuali sesi baru (`keep_hash`
/// sudah berbentuk hash, nilai `sessions.id`).
pub async fn delete_other_sessions(
    pool: &PgPool,
    user_id: Uuid,
    keep_hash: &str,
) -> Result<(), AuthError> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2")
        .bind(user_id)
        .bind(keep_hash)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Ambil nilai satu cookie dari header `Cookie:`.
pub fn cookie_value<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    cookie_header.split(';').find_map(|pair| {
        let (k, v) = pair.trim().split_once('=')?;
        (k == name).then_some(v)
    })
}

fn db_err(e: sqlx::Error) -> AuthError {
    AuthError::Internal(format!("database: {e}"))
}

/// Rejection extractor `AuthUser`: 401 polos. Halaman SSR Task 5 memakai
/// `require_auth` sendiri untuk redirect; API Task 6 mengembalikan JSON.
#[derive(Debug)]
pub struct AuthRejection;

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        (StatusCode::UNAUTHORIZED, "tidak terautentikasi").into_response()
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(axum::http::header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .and_then(|c| cookie_value(c, "intera_session"));
        let Some(token) = token else {
            return Err(AuthRejection);
        };
        authenticate(&state.pool, token)
            .await
            .map(|(user, _)| user)
            .ok_or(AuthRejection)
    }
}
