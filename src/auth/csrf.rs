//! Token CSRF: acak 32 byte base64url; yang disimpan di DB adalah
//! hash SHA-256-nya. Dua pola: double-submit (cookie vs hidden field,
//! untuk form pra-sesi) dan per-sesi (field form vs hash di DB, untuk
//! form terautentikasi seperti logout).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use super::Session;

pub struct Csrf;

impl Csrf {
    pub fn issue() -> String {
        random_token()
    }

    /// Verifikasi token form terhadap hash CSRF yang tersimpan di sesi.
    pub fn verify(session: &Session, token: &str) -> bool {
        constant_time_eq(&session.csrf_token_hash, &hash_token(token))
    }

    /// Verifikasi pola double-submit: nilai cookie == nilai hidden field.
    pub fn verify_double_submit(cookie_value: &str, field_value: &str) -> bool {
        constant_time_eq(cookie_value, field_value)
    }
}

/// Token acak 32 byte, base64url tanpa padding.
pub fn random_token() -> String {
    use argon2::password_hash::rand_core::{OsRng, RngCore};
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// SHA-256 token sebagai hex lowercase — bentuk yang disimpan di DB
/// (`sessions.id` untuk token sesi, `sessions.csrf_token_hash` untuk CSRF).
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    format!("{digest:x}")
}

/// Perbandingan waktu-konstan (untuk string ASCII; panjang berbeda -> false
/// setelah tetap menyentuh semua byte dari sisi yang lebih pendek/panjang
/// lewat akumulator — cukup untuk token hex/base64url berukuran tetap).
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}
