use axum::{Router, routing::get};

use crate::AppState;

/// Router dasar. Task berikutnya memperluas file ini (halaman SSR, API,
/// static assets, middleware keamanan).
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}
