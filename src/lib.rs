pub mod config;
pub mod content;
pub mod db;
pub mod web;

pub use config::{AppConfig, ConfigError};

use sqlx::PgPool;

/// State bersama yang dibawa router Axum.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: AppConfig,
}
