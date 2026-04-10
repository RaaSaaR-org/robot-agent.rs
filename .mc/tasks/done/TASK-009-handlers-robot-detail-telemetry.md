---
id: TASK-009
aliases:
- TASK-009
title: 'handlers: robot detail + telemetry'
slug: handlers-robot-detail-telemetry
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
- "[[TASK-016]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---





# handlers: robot detail + telemetry

## Description

Two read-only endpoints the server polls. Both just snapshot shared state — no sidecar call on the request path.

## Details

### Endpoints

- `GET /api/v1/robots/:id` → `RobotState` from `SharedState::snapshot()`. Returns 404 if `:id` doesn't match `config.robot_id` (the daemon manages exactly one robot).
- `GET /api/v1/robots/:id/telemetry` → `TelemetrySnapshot`. Source filled by TASK-016 (`telemetry::current()`).

### Current state (TS)

- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — find `/api/v1/robots/:id` and `/telemetry` handlers for the exact JSON shape.
- Server caller: `../robot-management-system/server/src/services/RobotManager.ts:417 (telemetry), :498 (robot detail)`. Polled on a regular interval.

### Rust implementation

- File: `crates/agent/src/api/robot.rs`
- Path extractor: `Path(robot_id): Path<String>`. Validate against `state.config.robot_id`; return `StatusCode::NOT_FOUND` on mismatch.
- Telemetry handler calls `telemetry::current(&state.embodiment)` (signature TBD in TASK-016) and wraps in `Json<TelemetrySnapshot>`.

Mount in `api/mod.rs` under the `/api/v1/robots/:id` prefix.

### Files to create/modify

- `crates/agent/src/api/robot.rs`
- `crates/agent/src/api/mod.rs`

## Test Strategy

- `cargo test -p robot_agent` — axum-test: GET valid robot id → 200; GET wrong id → 404.
- Smoke: `curl localhost:41243/api/v1/robots/$ROBOT_ID/telemetry`.
%% mc-links: [[TASK-005]] [[TASK-016]] %%
