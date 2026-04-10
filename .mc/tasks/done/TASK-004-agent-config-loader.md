---
id: TASK-004
aliases:
- TASK-004
title: 'agent: config loader (env + dotenv) — only Pi production vars'
slug: agent-config-loader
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
- "[[TASK-003]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: config loader

## Description

Read environment variables (with `.env` fallback) into a typed `Config` struct. **Only the variables actually set in the Pi production environment** — see `../emai-rms/pi/.env.example`. Skip everything related to LLM, A2A, federated, or compliance — those are dead code per the deep-research analysis.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/config/config.ts` — reads ~30 env vars including LLM keys, federated, OPENROUTER_*. Most are unused on the Pi.
- `../emai-rms/pi/.env.example` — the **canonical** Pi env template. `GEMINI_API_KEY` is blank, `FEDERATED_*` not set, `VLA_ENABLED` not set.

### Rust implementation

- File: `crates/agent/src/config.rs`
- Crates: `dotenvy = "0.15"`, `serde`, `anyhow`
- Pattern: `Config::from_env() -> anyhow::Result<Config>` — call `dotenvy::dotenv().ok()` once, then read each var.

Fields (only the ones the Pi actually sets):

```rust
pub struct Config {
    pub port: u16,                       // PORT, default 41243
    pub robot_id: String,                // ROBOT_ID
    pub robot_name: String,              // ROBOT_NAME
    pub robot_model: String,             // ROBOT_MODEL
    pub robot_type: String,              // ROBOT_TYPE (e.g. "so101")
    pub robot_class: String,             // ROBOT_CLASS
    pub server_url: String,              // SERVER_URL
    pub public_url: String,              // PUBLIC_URL
    pub hardware_sidecar_url: String,    // HARDWARE_SIDECAR_URL, default http://localhost:8765
    pub vla_server_url: Option<String>,  // VLA_SERVER_URL (optional — VLA disabled if absent)
}
```

**Do not add**: `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `LLM_PROVIDER`, `LLM_MODEL`, `FEDERATED_*`, `VLA_INFERENCE_HOST`, `VLA_INFERENCE_PORT`, `VLA_TIMEOUT_MS`, `AUTH_DISABLED`. Reason: not set in `emai-rms/pi/.env.example`. If a future task needs one, add it then.

`main.rs` calls `Config::from_env()?` at startup and stores the result in axum's `AppState`.

### Files to create/modify

- `crates/agent/src/config.rs`
- `crates/agent/src/main.rs` — call `Config::from_env()` before binding the listener; use `config.port` for the bind address
- `crates/agent/Cargo.toml` — add `dotenvy = "0.15"`

## Test Strategy

- `cargo test -p robot_agent` — unit test that sets env vars then asserts `Config::from_env()` returns expected values; another test asserts missing required vars fail with a clear error.
- Manual: `PORT=12345 cargo run -p robot_agent` — confirm logs show `listening on 0.0.0.0:12345`.
%% mc-links: [[TASK-003]] %%
