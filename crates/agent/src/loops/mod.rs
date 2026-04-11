//! Singleton background tasks spawned once at daemon startup.
//!
//! Each submodule owns one long-running `tokio::spawn`ed loop and exports a
//! `spawn_*` function that `main.rs` calls after `AppState` is built:
//!
//! - [`state_poller`] — polls `so101_sidecar.py` `/state` every 500ms and
//!   caches joint readings for the telemetry handler.
//! - [`safety_watchdog`] — ISO 10218-1 heartbeat timeout. Triggers a system
//!   e-stop if the server stops heartbeating for 30s.
//! - [`task_worker`] — drains the server-pushed `TaskQueue`, setting
//!   `current_task_id`/`current_task_name` on the shared robot state and
//!   honouring `wait` action durations.
//!
//! Per-skill runners (TASK-051) live under `crate::skills`, not here —
//! those are spawned per skill execute call and have a lifecycle tied to
//! individual requests rather than the daemon itself.

pub mod safety_watchdog;
pub mod state_poller;
pub mod task_worker;

pub use safety_watchdog::{spawn_safety_watchdog, DEFAULT_HEARTBEAT_TIMEOUT};
pub use state_poller::spawn_state_poller;
pub use task_worker::spawn_task_worker;
