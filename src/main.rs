use intera::config::AppConfig;
use intera::{AppState, db, web};

#[tokio::main]
async fn main() {
    let config = AppConfig::from_env().expect("konfigurasi tidak valid");
    let port = config.port;

    let pool = db::connect(&config)
        .await
        .expect("koneksi database / migrasi gagal");
    let state = AppState::new(pool, config);
    let app = web::router(state);

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind listener gagal");
    axum::serve(listener, app)
        .await
        .expect("server gagal berjalan");
}
