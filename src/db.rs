use sqlx::PgPool;

use crate::config::AppConfig;

/// Membuka pool PostgreSQL dan menjalankan seluruh migrasi tertanam
/// (`migrations/` via `sqlx::migrate!()`).
pub async fn connect(config: &AppConfig) -> Result<PgPool, sqlx::Error> {
    let pool = PgPool::connect(&config.database_url).await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}
