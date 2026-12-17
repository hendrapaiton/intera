use std::fmt;
use std::path::PathBuf;

/// Konfigurasi aplikasi dari environment variables.
///
/// - `DATABASE_URL` (wajib)
/// - `PORT` (default `3000`)
/// - `CONTENT_DIR` (default `content`)
/// - `ASSETS_DIR` (default `web/dist`)
/// - `COOKIE_SECURE` (default `false` untuk lokal)
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub port: u16,
    pub content_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub cookie_secure: bool,
}

#[derive(Debug)]
pub enum ConfigError {
    MissingDatabaseUrl,
    InvalidPort(String),
    InvalidCookieSecure(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::MissingDatabaseUrl => {
                write!(f, "environment variable DATABASE_URL wajib diisi")
            }
            ConfigError::InvalidPort(value) => {
                write!(f, "PORT tidak valid: {value:?}")
            }
            ConfigError::InvalidCookieSecure(value) => {
                write!(f, "COOKIE_SECURE tidak valid: {value:?}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

impl AppConfig {
    pub fn from_env() -> Result<AppConfig, ConfigError> {
        let database_url = std::env::var("DATABASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::MissingDatabaseUrl)?;

        let port_raw = env_or("PORT", "3000");
        let port: u16 = port_raw
            .trim()
            .parse()
            .map_err(|_| ConfigError::InvalidPort(port_raw.clone()))?;

        let cookie_secure_raw = env_or("COOKIE_SECURE", "false");
        let cookie_secure = parse_bool(&cookie_secure_raw)
            .ok_or(ConfigError::InvalidCookieSecure(cookie_secure_raw))?;

        Ok(AppConfig {
            database_url,
            port,
            content_dir: PathBuf::from(env_or("CONTENT_DIR", "content")),
            assets_dir: PathBuf::from(env_or("ASSETS_DIR", "web/dist")),
            cookie_secure,
        })
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}
