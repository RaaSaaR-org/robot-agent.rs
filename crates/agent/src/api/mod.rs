//! HTTP API surface — axum router and shared `AppState`.
//!
//! Handler stubs in the submodules are filled in by TASK-008..015. The
//! shared state passed to every handler lives here.

pub mod agent_card;
pub mod command;
pub mod health;
pub mod robot;
pub mod safety;
pub mod skills;
pub mod tasks;
pub mod vla;

use std::sync::Arc;

use axum::{
    routing::{get, post},
    Router,
};
use robot_agent_api::types::AgentCard;

use crate::clients::sidecar::{JointReadings, SidecarClient};
use crate::clients::vla_server::VlaServerClient;
use crate::config::Config;
use crate::embodiment::Embodiment;
use crate::host_metrics::HostMetrics;
use crate::skills::SkillRegistry;
use crate::state::{CommandLog, SafetyState, SharedState, TaskQueue};

/// Axum app state. Cloned cheaply per request via the `State<AppState>`
/// extractor. `Config` and `Embodiment` are read-only after startup so they
/// live behind `Arc`; `SharedState` and `SidecarClient` are already cheap
/// to clone (each wraps an `Arc` internally).
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub state: SharedState,
    pub embodiment: Arc<Embodiment>,
    pub sidecar: SidecarClient,
    /// `None` when `VLA_SERVER_URL` is unset — the daemon still serves
    /// every non-VLA endpoint, but `/skills/execute` and
    /// `/vla/model/switch` return 503 until the client is configured.
    pub vla_server: Option<VlaServerClient>,
    pub host_metrics: Arc<HostMetrics>,
    pub commands: CommandLog,
    pub tasks: TaskQueue,
    pub safety_state: SafetyState,
    pub agent_card: Arc<AgentCard>,
    pub joint_readings: JointReadings,
    pub skill_registry: SkillRegistry,
}

impl AppState {
    pub fn new(
        config: Config,
        state: SharedState,
        embodiment: Embodiment,
        sidecar: SidecarClient,
        vla_server: Option<VlaServerClient>,
        host_metrics: HostMetrics,
    ) -> Self {
        let agent_card = agent_card::build(&config);
        Self {
            config: Arc::new(config),
            state,
            embodiment: Arc::new(embodiment),
            sidecar,
            vla_server,
            host_metrics: Arc::new(host_metrics),
            commands: CommandLog::new(),
            tasks: TaskQueue::new(),
            safety_state: SafetyState::new(),
            agent_card,
            joint_readings: JointReadings::new(),
            skill_registry: SkillRegistry::new(),
        }
    }
}

/// Build the full axum router. New endpoints land here as their handler
/// tasks (TASK-009..015) are completed.
pub fn build_router(app_state: AppState) -> Router {
    Router::new()
        .route("/health", get(health::root))
        .route("/api/v1/health", get(health::api_v1))
        .route("/api/v1/register", get(health::register))
        .route("/api/v1/robots/:id", get(robot::get_robot))
        .route("/api/v1/robots/:id/telemetry", get(robot::get_telemetry))
        .route("/api/v1/robots/:id/commands", get(robot::get_commands))
        .route("/api/v1/robots/:id/command", post(command::post_command))
        .route(
            "/api/v1/robots/:id/tasks",
            post(tasks::post_task).get(tasks::get_tasks),
        )
        .route(
            "/api/v1/robots/:id/tasks/:task_id",
            axum::routing::delete(tasks::delete_task),
        )
        .route("/api/v1/robots/:id/safety", get(safety::get_safety))
        .route("/api/v1/robots/:id/safety/estop", get(safety::get_estop).post(safety::post_estop))
        .route(
            "/api/v1/robots/:id/safety/estop/reset",
            post(safety::post_estop_reset),
        )
        .route(
            "/api/v1/robots/:id/safety/heartbeat",
            post(safety::post_heartbeat),
        )
        .route(
            "/.well-known/agent-card.json",
            get(agent_card::get_agent_card),
        )
        .route(
            "/api/v1/robots/:id/skills/execute",
            post(skills::post_execute),
        )
        .route("/api/v1/robots/:id/vla", get(vla::get_vla))
        .route("/api/v1/robots/:id/vla/start", post(vla::post_start))
        .route("/api/v1/robots/:id/vla/stop", post(vla::post_stop))
        .route("/api/v1/robots/:id/vla/model", get(vla::get_model))
        .route(
            "/api/v1/robots/:id/vla/model/switch",
            post(vla::post_model_switch),
        )
        .route("/api/v1/robots/:id/vla/metrics", get(vla::get_metrics))
        .with_state(app_state)
}
