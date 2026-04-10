---
id: TASK-013
aliases:
- TASK-013
title: 'handlers: safety (status, heartbeat, e-stop, e-stop reset)'
slug: handlers-safety-endpoints
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- rest
sprint: ''
depends_on:
- "[[TASK-005]]"
- "[[TASK-007]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handlers: safety endpoints

## Description

Four safety endpoints the server uses to monitor and control the robot's safety state. The actual watchdog loop that triggers e-stop on missing heartbeats is TASK-018.

## Details

### Endpoints

- `GET /api/v1/robots/:id/safety` → `SafetyStatus { estopped, last_heartbeat, violations }`
- `POST /api/v1/robots/:id/safety/heartbeat` — server pings every Ns; updates `last_heartbeat`. Returns 200, no body.
- `POST /api/v1/robots/:id/safety/estop` — trigger e-stop. Sets `state.status = Estopped`, calls `hardware.send_action(Stop)` immediately, records the violation.
- `POST /api/v1/robots/:id/safety/estop/reset` — clear the e-stop state. Returns 409 if there are unresolved violations.

### Current state (TS)

- `../robot-management-system/robot-agent/src/safety/SafetyMonitor.ts` — full safety logic. Read for: ISO 10218-1 force/speed limits, communication timeout (30s), violation taxonomy.
- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — handler shapes
- Server caller: `../robot-management-system/server/src/services/RobotManager.ts` (search for `safety`)

### Rust implementation

- File: `crates/agent/src/api/safety.rs` (handlers) — separate from `crates/agent/src/safety.rs` (the monitor + watchdog from TASK-018)
- The handlers update `state.safety: Arc<RwLock<SafetyState>>` (new field in `AppState`).
- E-stop is **fast-path**: it must always succeed within ms even if the sidecar is unhealthy. Spawn `hardware.send_action(Stop)` but don't await — fire-and-forget; the truth is the local state flag.

### Files to create/modify

- `crates/agent/src/api/safety.rs`
- `crates/agent/src/api/mod.rs`
- `crates/agent/src/state.rs` — add `safety: Arc<RwLock<SafetyState>>` to `AppState`

## Test Strategy

- `cargo test -p robot_agent` — heartbeat updates `last_heartbeat`; e-stop sets flag and rejects subsequent commands (TASK-010 enforces this); reset clears flag.
- E-stop latency: assert handler returns within 50ms even with the sidecar unreachable (use wiremock with a 5s delay on `/action`).
%% mc-links: [[TASK-005]] [[TASK-007]] %%
