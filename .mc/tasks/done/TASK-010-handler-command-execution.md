---
id: TASK-010
aliases:
- TASK-010
title: 'handler: command execution (POST /command)'
slug: handler-command-execution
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



# handler: command execution

## Description

`POST /api/v1/robots/:id/command` — server pushes a command (move, grip, stop, etc.). The handler validates against the embodiment's safety bounds (TASK-013 e-stop check first), forwards to `HardwareClient::send_action`, and returns a `CommandResult`.

## Details

### Endpoint

`POST /api/v1/robots/:id/command` body: `Command { kind, payload }` → `CommandResult { id, status, started_at, finished_at, error }`.

### Current state (TS)

- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — find `POST .../command`
- `../robot-management-system/robot-agent/src/robot/CommandExecutor.ts` — actual execution flow (validation, forward to hardware, error mapping)
- Server caller: `../robot-management-system/server/src/services/RobotManager.ts:394`

### Rust implementation

- File: `crates/agent/src/api/command.rs`
- Flow:
  1. Extract `Command` from JSON body
  2. Check `state.read().status != Estopped` — return 409 if e-stopped
  3. Translate `Command` → sidecar `Action` (the `From` impl lives in `crates/agent/src/hardware.rs`)
  4. Call `state.hardware.send_action(&action).await`
  5. Update `SharedState` (status → `Executing`, then back to `Idle` on completion)
  6. Append to in-memory command history (TASK-011 will share the history store)
  7. Return `CommandResult`

### Files to create/modify

- `crates/agent/src/api/command.rs`
- `crates/agent/src/api/mod.rs` — mount route

## Test Strategy

- `cargo test -p robot_agent` — wiremock for the sidecar, axum-test for the handler. Test happy path + e-stopped path + sidecar timeout path.
%% mc-links: [[TASK-007]] %%
