//! robot-agent — Rust port of the NeoDEM robot-agent daemon.
//!
//! `main.rs` only wires things up. Concerns live under:
//!
//! - `api/`      — axum HTTP handlers (`build_router`, `AppState`)
//! - `clients/`  — outbound HTTP clients (sidecar, vla-server)
//! - `config.rs` — env → `Config`
//! - `embodiment.rs` — so101.yaml loader
//! - `state/`    — shared runtime state (robot, commands, tasks, safety)
//! - `loops/`    — singleton background tasks (state_poller,
//!                 safety_watchdog, task_worker)
//! - `skills/`   — per-skill closed-loop runner + abort registry
//! - `host_metrics.rs` — host CPU/RAM/temp via sysinfo
//! - `util/`     — time helpers

mod api;
mod clients;
mod config;
mod embodiment;
mod host_metrics;
mod loops;
mod skills;
mod state;
mod util;

use std::time::Duration;

use anyhow::Result;
use tokio::net::TcpListener;
use tracing::info;

use crate::api::{build_router, AppState};
use crate::clients::sidecar::SidecarClient;
use crate::clients::vla_server::VlaServerClient;
use crate::config::Config;
use crate::host_metrics::HostMetrics;
use crate::state::SharedState;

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
    let vla_server = match config.vla_server_url.as_deref() {
        Some(url) => {
            info!(url, "vla-server configured");
            Some(VlaServerClient::new(url)?)
        }
        None => {
            info!("vla-server URL not set — /skills/execute and /vla/model/switch will return 503");
            None
        }
    };
    let host_metrics = HostMetrics::from_config(&config);

    let state = SharedState::from_config(&config);
    let port = config.port;
    let app_state = AppState::new(
        config,
        state,
        embodiment,
        sidecar,
        vla_server,
        host_metrics,
    );

    // Spawn all three singleton background loops before binding the
    // listener. Any tasks pushed during startup are picked up immediately.
    loops::spawn_task_worker(app_state.clone());
    loops::spawn_state_poller(
        app_state.sidecar.clone(),
        app_state.state.clone(),
        app_state.joint_readings.clone(),
        Duration::from_millis(500),
    );
    loops::spawn_safety_watchdog(
        app_state.clone(),
        loops::DEFAULT_HEARTBEAT_TIMEOUT,
        Duration::from_secs(1),
    );

    let app = build_router(app_state);

    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).await?;
    info!("robot-agent listening on {addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
