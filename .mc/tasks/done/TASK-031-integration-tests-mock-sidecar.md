---
id: TASK-031
aliases:
- TASK-031
title: 'tests: integration suite with mock so101_sidecar'
slug: integration-tests-mock-sidecar
status: done
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- deploy
- testing
sprint: ''
depends_on:
- "[[TASK-014]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---


# tests: integration suite

## Description

End-to-end test suite that boots the daemon against a mock `so101_sidecar.py` (a small axum server defined in tests). Hits every REST endpoint and verifies the wire format matches what the real server expects.

## Details

### Approach

- File: `crates/agent/tests/integration.rs`
- Setup: in each test, spawn a mock sidecar on a random port, set `HARDWARE_SIDECAR_URL` to it, spawn the daemon with `axum-test::TestServer` (or run the real `main` on a random port), exercise.
- Reuse `RobotAgentClient` from `robot_agent_api` for the requests — that's what catches drift between client + server.

### Coverage

One test per endpoint (~22 tests). Plus:
- E-stop happy path (TASK-013)
- Heartbeat watchdog timeout (TASK-018)
- Task queue full (TASK-011)
- Command rejected when e-stopped (TASK-010)
- Sidecar 500 → daemon logs warning, doesn't crash (TASK-017)

### Files to create/modify

- `crates/agent/tests/integration.rs`
- `crates/agent/tests/common/mod.rs` — mock sidecar + helpers
- `crates/agent/Cargo.toml` — `[dev-dependencies]`: `axum-test`, `wiremock`, `tokio-test`

## Test Strategy

This task **is** the test strategy. Verification: `cargo test -p robot_agent` is green and covers every route added in TASK-008..015.
%% mc-links: [[TASK-014]] %%
