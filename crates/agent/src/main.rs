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

use crate::config::Config;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "robot_agent=info,tower_http=info".into()),
        )
        .init();

    let config = Config::from_env()?;
    info!(
        robot_id = %config.robot_id,
        robot_type = %config.robot_type,
        sidecar = %config.hardware_sidecar_url,
        "loaded config"
    );

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let addr = format!("0.0.0.0:{}", config.port);
    let listener = TcpListener::bind(&addr).await?;
    info!("robot-agent (scaffold) listening on {addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
