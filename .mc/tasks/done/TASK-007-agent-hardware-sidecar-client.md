---
id: TASK-007
aliases:
- TASK-007
title: 'agent: hardware sidecar HTTP client (so101_sidecar.py on :8765)'
slug: agent-hardware-sidecar-client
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
- "[[TASK-004]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: hardware sidecar HTTP client

## Description

Async HTTP client for `so101_sidecar.py` running on `:8765`. **This is the only real work the daemon does.** Almost every REST handler in TASK-008..014 is a thin wrapper around one or two of these calls.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/hardware/HardwareClient.ts` — TS client. Read this end-to-end before porting; method names + URL paths must match.
- `../robot-management-system/robot-agent/hardware/so101_sidecar.py` — the Python server. Look at the route handlers (`@app.get("/health")`, `@app.post("/action")`, etc.) to confirm the wire format. Don't trust the TS client alone — verify against the Python truth.

The sidecar exposes (read `so101_sidecar.py` to confirm):
- `GET /health` — `{"connected": bool, "robot_id": ..., "joint_count": ...}`
- `GET /state` — current joint positions, velocities, gripper state
- `POST /action` — send a target action (joint deltas or absolute positions)
- `POST /vla/start` — spawn `vla_runner.py` with model name + task
- `POST /vla/stop` — kill the VLA subprocess
- `GET /vla/status` — is VLA running?
- `POST /record/start` — spawn `recorder.py` to capture a teleop episode
- `POST /record/stop` — stop recorder, return dataset path

### Rust implementation

- File: `crates/agent/src/hardware.rs`
- Crates: `reqwest`, `serde`, `serde_json`, `anyhow`, `url`

```rust
#[derive(Clone)]
pub struct HardwareClient {
    base_url: Url,
    http: reqwest::Client,
}

impl HardwareClient {
    pub fn new(base_url: &str) -> anyhow::Result<Self> { ... } // 2s connect timeout
    pub async fn health(&self) -> anyhow::Result<HardwareHealth>;
    pub async fn state(&self) -> anyhow::Result<HardwareState>;
    pub async fn send_action(&self, action: &Action) -> anyhow::Result<ActionResult>;
    pub async fn vla_start(&self, req: &VlaStartRequest) -> anyhow::Result<()>;
    pub async fn vla_stop(&self) -> anyhow::Result<()>;
    pub async fn vla_status(&self) -> anyhow::Result<VlaStatus>;
    pub async fn record_start(&self, req: &RecordStartRequest) -> anyhow::Result<()>;
    pub async fn record_stop(&self) -> anyhow::Result<RecordStopResponse>;
}
```

Define the request/response types as private to this module (they are sidecar wire types, not the daemon's public REST DTOs from `robot_agent_api`). The handler tasks (TASK-010, TASK-014) translate between sidecar wire types and `robot_agent_api` types.

`HardwareClient` instance is held by `AppState` (TASK-005) so handlers can `state.hardware.send_action(...)`.

### Files to create/modify

- `crates/agent/src/hardware.rs`
- `crates/agent/src/api/mod.rs` — add `hardware: HardwareClient` to `AppState`

## Test Strategy

- `cargo test -p robot_agent` with `wiremock` — stub each sidecar endpoint, assert the client sends the right method/path/body and parses the response.
- Manual: `python ../robot-management-system/robot-agent/hardware/so101_sidecar.py` (in dummy mode without real hardware) on :8765, then `cargo run -p robot_agent` and curl daemon endpoints — should round-trip end-to-end.
%% mc-links: [[TASK-001]] [[TASK-003]] [[TASK-004]] %%
