pub mod auth;
pub mod config;
pub mod content;
pub mod db;
pub mod web;

pub use auth::LoginRateLimiter;
pub use config::{AppConfig, ConfigError};

use std::sync::Arc;

use sqlx::PgPool;

/// State bersama yang dibawa router Axum.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: AppConfig,
    pub rate_limiter: Arc<LoginRateLimiter>,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig) -> Self {
        Self {
            pool,
            config,
            rate_limiter: Arc::new(LoginRateLimiter::new()),
        }
    }
}
