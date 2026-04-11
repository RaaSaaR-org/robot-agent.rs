// Everything under skills/ is consumed by TASK-052 when /skills/execute
// and /vla/start get rewired onto the in-process runner. Until then, the
// dead_code + unused_imports lints are noise.
#![allow(dead_code, unused_imports)]

//! Per-skill closed-loop machinery.
//!
//! Three sibling modules build the skill runner piece by piece:
//!
//! - [`clipper`] — pure `clip_action_deltas` function (delta-rate
//!   limiter). No I/O, exhaustively unit-tested.
//! - [`runner`] — the 5 Hz `run_skill` loop: capture → predict →
//!   execute. Takes a [`SkillContext`] + [`SkillTask`] + abort flag,
//!   returns a [`SkillResult`].
//! - [`registry`] — one-slot [`SkillRegistry`] that spawns `run_skill`
//!   on a tokio task and exposes `start` / `await_current` / `abort` /
//!   `state` for the HTTP handlers.
//!
//! The `/skills/execute` and `/vla/start` HTTP handlers are wired to
//! this module in TASK-052.

pub mod clipper;
pub mod registry;
pub mod runner;

pub use registry::{SkillRegistry, SkillRunState, StartError};
pub use runner::{SkillContext, SkillResult, SkillStatus, SkillTask};
