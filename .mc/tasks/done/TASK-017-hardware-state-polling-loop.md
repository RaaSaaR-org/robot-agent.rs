---
id: TASK-017
aliases:
- TASK-017
title: 'agent: hardware state polling loop'
slug: hardware-state-polling-loop
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- loops
sprint: ''
depends_on:
- "[[TASK-005]]"
- "[[TASK-007]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: hardware state polling loop

## Description

Background tokio task that polls `so101_sidecar.py` `/state` every Ns and updates `SharedState`. This is what keeps `RobotState.joints` and `RobotState.pose` fresh between command executions. Replaces the TS `SimulationEngine` 100ms tick — on the Pi the truth is the real arm, not a simulation.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/robot/state.ts` — calls `hardwareClient.init()` which sets up periodic polling. Read for the cadence and the joint-state translation.
- `../robot-management-system/robot-agent/src/robot/SimulationEngine.ts` — 100ms simulation tick, **NOT being ported** (TASK-042 deferred).

### Rust implementation

- File: `crates/agent/src/hardware.rs` (new function `spawn_polling_loop`) called from `main.rs` after constructing `AppState`.

```rust
pub fn spawn_polling_loop(
    hw: HardwareClient,
    state: SharedState,
    interval: Duration,  // start with 500ms, tune later
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(interval);
        loop {
            tick.tick().await;
            match hw.state().await {
                Ok(hw_state) => {
                    let mut s = state.write().await;
                    s.joints = hw_state.joints;
                    s.pose = hw_state.pose;
                    s.last_update = now_iso();
                }
                Err(e) => tracing::warn!(error = %e, "sidecar /state poll failed"),
            }
        }
    })
}
```

Failures are logged but don't kill the loop — the safety watchdog (TASK-018) handles sustained sidecar outages.

### Files to create/modify

- `crates/agent/src/hardware.rs` — add `spawn_polling_loop`
- `crates/agent/src/main.rs` — call it after `AppState` construction

## Test Strategy

- `cargo test -p robot_agent` — wiremock the sidecar, spawn the loop with 50ms interval, assert the state is updated within 200ms; then make wiremock return 500 and assert the loop survives.
- Manual: run against a real sidecar, observe joint values changing in `GET /api/v1/robots/$ID`.
%% mc-links: [[TASK-005]] [[TASK-007]] %%
