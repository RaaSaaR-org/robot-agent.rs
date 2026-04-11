---
id: TASK-018
aliases:
- TASK-018
title: 'agent: safety heartbeat watchdog (ISO 10218-1 communication timeout)'
slug: safety-heartbeat-watchdog
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- loops
- safety
sprint: ''
depends_on:
- "[[TASK-013]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: safety heartbeat watchdog

## Description

Background tokio task that triggers an e-stop if `SafetyState.last_heartbeat` ages past 30s without a fresh ping from the server. ISO 10218-1 communication timeout.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/safety/SafetyMonitor.ts` — full safety monitor. The relevant part for this task is the heartbeat aging check (search for `heartbeat`, `30000`, `COMMUNICATION_TIMEOUT`).

### Rust implementation

- File: `crates/agent/src/safety.rs`
- Pattern: tokio task with `interval(Duration::from_secs(1))`. Each tick: read `state.safety.last_heartbeat`, compute age, if `age > 30s` and not already e-stopped → call the same e-stop logic as the `POST /safety/estop` handler (TASK-013). Record violation `SafetyViolation::HeartbeatTimeout`.

```rust
pub fn spawn_watchdog(
    safety: Arc<RwLock<SafetyState>>,
    hw: HardwareClient,
    timeout: Duration,  // 30s
) -> tokio::task::JoinHandle<()> { ... }
```

Idempotent — once e-stopped, the watchdog stops triggering until reset.

### Files to create/modify

- `crates/agent/src/safety.rs` — add watchdog spawn function
- `crates/agent/src/main.rs` — call it after `AppState` construction

## Test Strategy

- `cargo test -p robot_agent` — set `last_heartbeat` to 31s ago, run one watchdog tick, assert e-stopped + violation recorded; reset, set heartbeat to now, tick, assert still safe.
- Latency test: assert e-stop reacts within 2s of crossing the 30s threshold.
%% mc-links: [[TASK-013]] %%
