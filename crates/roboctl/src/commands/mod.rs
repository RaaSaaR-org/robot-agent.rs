//! Subcommand implementations. One file per top-level subcommand,
//! matching the TS layout in `robot-agent/cli/src/commands/`. Each
//! submodule exposes an async `run(...)` function that `main::dispatch`
//! awaits.
//!
//! Conventions:
//! - Handlers take `&RobotAgentClient`, an `OutputFormat`, and an
//!   optional resolved `robot_id` where relevant.
//! - On success they print to stdout and return `Ok(())`; errors
//!   bubble up via `anyhow::Result` and `main` prints them with a
//!   non-zero exit code.
//! - `OutputFormat::Json` always emits `serde_json::to_string_pretty`
//!   on the response DTO. `Table` and `Minimal` use tiny in-crate
//!   formatters until TASK-028 introduces proper table printing.

pub mod control;
pub mod health;
pub mod history;
pub mod lerobot;
pub mod repl;
pub mod robot;
pub mod status;
pub mod telemetry;
