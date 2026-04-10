---
id: TASK-003
aliases:
- TASK-003
title: 'agent: split main.rs into modules (config, state, api, hardware, safety, embodiment)'
slug: agent-module-skeleton
status: backlog
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- foundation
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# agent: module skeleton

## Description

Split `crates/agent/src/main.rs` into a module tree so subsequent tasks have a place to land. No new behavior.

## Details

### Current state (Rust)

- `crates/agent/src/main.rs` is the Phase A scaffold: tracing init + axum router with `GET /health`. Single file, ~30 lines.

### Rust implementation

Create empty modules that the rest of the foundation tasks fill in:

```
crates/agent/src/
├── main.rs           # tracing init, config load, build router, serve
├── config.rs         # TASK-004
├── state.rs          # TASK-005
├── embodiment.rs     # TASK-006
├── hardware.rs       # TASK-007
├── api/
│   ├── mod.rs        # router + AppState
│   ├── health.rs     # TASK-008
│   ├── robot.rs      # TASK-009
│   ├── command.rs    # TASK-010
│   ├── tasks.rs      # TASK-011
│   ├── skills.rs     # TASK-012
│   ├── safety.rs     # TASK-013
│   ├── vla.rs        # TASK-014
│   └── agent_card.rs # TASK-015
├── telemetry.rs      # TASK-016
└── safety.rs         # TASK-018 watchdog (separate from api/safety.rs handlers)
```

Each new file should compile but be empty except for a doc comment pointing at its task.

`main.rs` after the split:

```rust
mod api;
mod config;
mod embodiment;
mod hardware;
mod safety;
mod state;
mod telemetry;
```

The router still only mounts `GET /health` for now — actual handlers come later.

### Files to create/modify

- All paths above under `crates/agent/src/`
- Update `crates/agent/src/main.rs` to declare modules

## Test Strategy

- `cargo check -p robot_agent` clean (no warnings other than `dead_code` which is expected for stubs)
- `cargo run -p robot_agent` still serves `GET /health → ok`
