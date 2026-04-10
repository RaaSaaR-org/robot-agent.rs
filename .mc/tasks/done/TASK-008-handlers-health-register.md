---
id: TASK-008
aliases:
- TASK-008
title: 'handlers: health + register'
slug: handlers-health-register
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
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handlers: health + register

## Description

Implement the three discovery endpoints the server hits at robot registration.

## Details

### Endpoints

- `GET /health` — top-level liveness, returns `"ok"` (already exists in scaffold; move it under the new module)
- `GET /api/v1/health` — same payload, different path. Returns JSON `{"status": "ok", "robot_id": "..."}`.
- `GET /api/v1/register` — registration metadata. Returns the `RegisterInfo` DTO from `robot_agent_api::types`: robot_id, public_url, agent_card_url, list of supported endpoints.

### Current state (TS)

- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — search for `/api/v1/health`, `/api/v1/register` to find the response shapes
- Server caller: `../robot-management-system/server/src/services/RobotManager.ts:219, 477` reads these on first contact

### Rust implementation

- File: `crates/agent/src/api/health.rs`
- Crates: `axum`, `robot_agent_api::types`
- Pattern: each handler is `async fn name(State(state): State<AppState>) -> Json<T>`

Mount in `crates/agent/src/api/mod.rs`:

```rust
Router::new()
    .route("/health", get(health::root))
    .route("/api/v1/health", get(health::api_v1))
    .route("/api/v1/register", get(health::register))
    .with_state(app_state)
```

`register()` builds the `RegisterInfo` from `state.config` (public_url, robot_id) and a hardcoded list of endpoint paths matching what TASK-009..015 will mount.

### Files to create/modify

- `crates/agent/src/api/health.rs`
- `crates/agent/src/api/mod.rs` — mount routes

## Test Strategy

- `cargo test -p robot_agent` — axum `TestServer` (use `axum-test` crate), GET each endpoint, assert status 200 + body shape.
- Manual: `curl localhost:41243/api/v1/register | jq` after `cargo run`.
%% mc-links: [[TASK-005]] %%
