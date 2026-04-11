//! Mutable/shared runtime state.
//!
//! All axum handlers and background loops share these via `AppState` clones.
//! Each submodule owns one concern:
//!
//! - [`robot`] — the canonical `Robot` snapshot (identity + pose + status)
//!   under `Arc<RwLock>`. Refreshes `last_seen` on every read so the server's
//!   freshness check works even without a connected sidecar.
//! - [`commands`] — in-memory ring buffer of recently-executed commands.
//! - [`tasks`] — server-pushed task queue with priority sort + a
//!   notify-driven worker interface.
//! - [`safety`] — mutable e-stop / heartbeat state; the ISO 10218-1
//!   watchdog (in `crate::loops::safety_watchdog`) reads it.

pub mod commands;
pub mod robot;
pub mod safety;
pub mod tasks;

pub use commands::CommandLog;
pub use robot::SharedState;
pub use safety::SafetyState;
pub use tasks::{CancelResult, TaskQueue};
