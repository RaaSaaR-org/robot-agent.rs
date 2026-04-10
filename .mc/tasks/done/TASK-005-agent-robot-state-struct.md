---
id: TASK-005
aliases:
- TASK-005
title: 'agent: robot state struct + Arc<RwLock<RobotState>>'
slug: agent-robot-state-struct
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- foundation
sprint: ''
depends_on:
- "[[TASK-001]]"
- "[[TASK-003]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: robot state struct

## Description

Maintain a single shared `RobotState` (the DTO from `robot_agent_api::types`) inside `Arc<RwLock<RobotState>>` so all axum handlers can read/write it concurrently. **No simulation tick** — the state is updated by the hardware polling loop (TASK-017) reflecting what `so101_sidecar.py` reports. The TS `SimulationEngine` is dev-only convenience and is NOT being ported (TASK-042 deferred).

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/robot/state.ts` — the `RobotStateManager` class. Coordinates state updates, persistence, simulation tick, command queue, safety, hardware client. We are porting the **shared-state ownership** part only; the rest is split across other tasks.
- `../robot-management-system/robot-agent/src/robot/types.ts` — type definitions (mirrored in `robot_agent_api::types` per TASK-001).

### Rust implementation

- File: `crates/agent/src/state.rs`
- Crates: `tokio::sync::RwLock`, `std::sync::Arc`, `robot_agent_api::types::RobotState`

```rust
use robot_agent_api::types::RobotState;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct SharedState {
    inner: Arc<RwLock<RobotState>>,
}

impl SharedState {
    pub fn new(initial: RobotState) -> Self { ... }
    pub async fn read(&self) -> tokio::sync::RwLockReadGuard<'_, RobotState> { ... }
    pub async fn write(&self) -> tokio::sync::RwLockWriteGuard<'_, RobotState> { ... }
    /// Helper for the common "read a snapshot, drop the lock fast" pattern.
    pub async fn snapshot(&self) -> RobotState { ... }
}
```

`AppState` (in `crates/agent/src/api/mod.rs`) holds a `SharedState` plus the `Config` from TASK-004 plus the `HardwareClient` from TASK-007. axum `State<AppState>` extractor gives every handler access.

The initial `RobotState` is built from `Config` at startup (id, name, model from env; pose default (0,0,0); status `idle`).

### Files to create/modify

- `crates/agent/src/state.rs`
- `crates/agent/src/api/mod.rs` — define `AppState { config, state, hardware }`
- `crates/agent/src/main.rs` — construct `SharedState` and `AppState`, pass to router via `.with_state(...)`

## Test Strategy

- `cargo test -p robot_agent` — concurrent read/write test: spawn 10 readers + 1 writer, assert no deadlock and writer's update is visible.
- Compile-only: TASK-009 (telemetry handler) will use `SharedState::snapshot()` — that handler builds proves the API is right.
%% mc-links: [[TASK-001]] [[TASK-003]] %%
