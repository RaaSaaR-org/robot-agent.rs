//! robot-agent — Rust port of the NeoDEM robot-agent daemon.
//!
//! Module skeleton lives in sibling files; handlers and behavior arrive in
//! TASK-004..018. Run `mc task next` inside this repo to see what to build
//! next.

mod api;
mod clients;
mod config;
mod embodiment;
mod safety;
mod state;
mod telemetry;
mod util;

use anyhow::Result;
use tokio::net::TcpListener;
use tracing::info;

use std::time::Duration;

use crate::api::{build_router, AppState};
use crate::clients::sidecar::{spawn_polling_loop, SidecarClient};
use crate::config::Config;
use crate::state::SharedState;
use crate::telemetry::{parse_robot_type, Telemetry};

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

    let embodiment = embodiment::load_so101()?;
    info!(
        embodiment = %embodiment.embodiment_tag,
        joints = embodiment.proprioception.joint_names.len(),
        "loaded embodiment"
    );

    let sidecar = SidecarClient::new(&config.hardware_sidecar_url)?;
    let telemetry = Telemetry::new(
        config.robot_id.clone(),
        parse_robot_type(&config.robot_type),
    );

    let state = SharedState::from_config(&config);
    let port = config.port;
    let app_state = AppState::new(config, state, embodiment, sidecar, telemetry);

    // Spawn the task queue worker before binding the listener so any tasks
    // pushed during startup are picked up immediately.
    {
        let worker_state = app_state.clone();
        tokio::spawn(async move {
            api::tasks::run_worker(worker_state).await;
        });
    }

    // Spawn the sidecar state polling loop. Replaces the TS SimulationEngine
    // tick — on the Pi the truth is the real arm via the sidecar.
    spawn_polling_loop(
        app_state.sidecar.clone(),
        app_state.state.clone(),
        app_state.joint_readings.clone(),
        Duration::from_millis(500),
    );

    // Spawn the ISO 10218-1 heartbeat watchdog. Grace period until the
    // first server heartbeat arrives; then a 30s timeout triggers a
    // system e-stop.
    safety::spawn_watchdog(
        app_state.clone(),
        safety::DEFAULT_HEARTBEAT_TIMEOUT,
        Duration::from_secs(1),
    );

    let app = build_router(app_state);

    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).await?;
    info!("robot-agent (scaffold) listening on {addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
