//! CLI ingest: terbitkan/rollback versi lesson dari disk ke DB.
//!
//! `intera-ingest publish --source <dir> [--content-dir content]`
//! `intera-ingest rollback --slug <slug> --to-version <n>`
//!
//! Membutuhkan `DATABASE_URL`. Sukses mencetak JSON satu baris ke stdout;
//! gagal mencetak pesan ke stderr dan keluar dengan kode 1.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use intera::content::{publish, rollback};
use intera::{config::AppConfig, db};

#[derive(Parser)]
#[command(name = "intera-ingest", about = "Publish/rollback versi lesson Intera")]
struct Cli {
    /// Direktori konten tujuan (versi immutable <slug>/v<n>/).
    #[arg(long, global = true, default_value = "content")]
    content_dir: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Validasi, sanitasi, dan terbitkan satu direktori lesson.
    Publish {
        /// Direktori sumber berisi manifest.json + lesson.html.
        #[arg(long)]
        source: PathBuf,
    },
    /// Kembalikan pointer lesson ke versi yang sudah terbit.
    Rollback {
        #[arg(long)]
        slug: String,
        #[arg(long = "to-version")]
        to_version: i32,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<String, String> {
    let cli = Cli::parse();
    let config = AppConfig::from_env().map_err(|e| e.to_string())?;
    let pool = db::connect(&config)
        .await
        .map_err(|e| format!("koneksi database / migrasi gagal: {e}"))?;

    match &cli.command {
        Command::Publish { source } => {
            let outcome = publish(&pool, &cli.content_dir, source)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string(&outcome).map_err(|e| e.to_string())
        }
        Command::Rollback { slug, to_version } => {
            rollback(&pool, slug, *to_version)
                .await
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "slug": slug,
                "version": to_version,
                "rolled_back": true,
            })
            .to_string())
        }
    }
}
