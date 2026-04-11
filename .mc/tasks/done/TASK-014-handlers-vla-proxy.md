---
id: TASK-014
aliases:
- TASK-014
title: 'handlers: VLA proxy (6 routes, all forward to sidecar)'
slug: handlers-vla-proxy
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
- "[[TASK-007]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handlers: VLA proxy

## Description

Six VLA endpoints the server calls. The Rust agent does **no VLA work itself** — it just forwards each call to `so101_sidecar.py`, which spawns/manages `vla_runner.py` (Python). This is a thin proxy layer.

## Details

### Endpoints

- `GET /api/v1/robots/:id/vla` → `VlaStatus`
- `POST /api/v1/robots/:id/vla/start` body: `{model, task}` → 200
- `POST /api/v1/robots/:id/vla/stop` → 200
- `GET /api/v1/robots/:id/vla/model` → `VlaModelInfo`
- `POST /api/v1/robots/:id/vla/model/switch` body: `{model}` → 200
- `GET /api/v1/robots/:id/vla/metrics` → `VlaMetrics`

### Current state (TS)

- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — find VLA routes; many are simple forwards to `HardwareClient` methods.
- `../robot-management-system/robot-agent/src/vla/vla-model-manager.ts` — TS model manager. **Mostly dead** per dead-code analysis; the only live part is the bits that proxy to the sidecar. Don't port the manager class; just call `HardwareClient::vla_*` from TASK-007.
- Server caller: `../robot-management-system/server/src/routes/robot.routes.ts:217 (status), :247 (start), :287 (stop)` and the VLA service for model/metrics.

### Rust implementation

- File: `crates/agent/src/api/vla.rs`
- Each handler is ~5 lines: extract path/body, call `state.hardware.vla_*`, wrap in `Json<...>`.
- Translate sidecar wire types → `robot_agent_api::types::Vla*` DTOs.

### Files to create/modify

- `crates/agent/src/api/vla.rs`
- `crates/agent/src/api/mod.rs`

## Test Strategy

- `cargo test -p robot_agent` — wiremock the sidecar, axum-test the handlers. One test per endpoint asserting it forwards to the right sidecar URL with the right body.
%% mc-links: [[TASK-007]] %%
