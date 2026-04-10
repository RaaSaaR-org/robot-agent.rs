//! HTTP API surface — axum router and shared `AppState`.
//!
//! Stub — handlers land in TASK-008..015. The router currently only mounts
//! `GET /health` from `main.rs` directly; once the handler tasks come in,
//! `build_router()` here will assemble the full surface.

pub mod agent_card;
pub mod command;
pub mod health;
pub mod robot;
pub mod safety;
pub mod skills;
pub mod tasks;
pub mod vla;
