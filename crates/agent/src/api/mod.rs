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

use crate::config::Config;
use crate::state::SharedState;

/// Axum app state. Cloned cheaply per request via the `State<AppState>`
/// extractor. The `Config` is wrapped in `Arc` because it's read-only after
/// startup; `SharedState` is already cheap to clone.
///
/// The `HardwareClient` field will be added by TASK-007.
#[derive(Clone)]
#[allow(dead_code)] // fields read by TASK-008..018
pub struct AppState {
    pub config: Arc<Config>,
    pub state: SharedState,
}

impl AppState {
    pub fn new(config: Config, state: SharedState) -> Self {
        Self {
            config: Arc::new(config),
            state,
        }
    }
}
