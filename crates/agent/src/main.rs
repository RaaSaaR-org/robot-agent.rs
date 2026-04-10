//! robot-agent — Rust port of the NeoDEM robot-agent daemon.
//!
//! Module skeleton lives in sibling files; handlers and behavior arrive in
//! TASK-004..018. Run `mc task next` inside this repo to see what to build
//! next.

mod api;
mod config;
mod embodiment;
mod hardware;
mod safety;
mod state;
mod telemetry;

use anyhow::Result;
use axum::{routing::get, Router};
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "robot_agent=info,tower_http=info".into()),
        )
        .init();

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(41243);
    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).await?;
    info!("robot-agent (scaffold) listening on {addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
