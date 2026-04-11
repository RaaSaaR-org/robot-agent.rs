---
id: TASK-032
aliases:
- TASK-032
title: 'tests: end-to-end roboctl ↔ robot-agent'
slug: e2e-roboctl-against-agent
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
- "[[TASK-027]]"
- "[[TASK-031]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---


# tests: roboctl ↔ daemon E2E

## Description

Spin up the real Rust daemon against a mock sidecar, then drive every roboctl subcommand against it via `assert_cmd` (or by importing the dispatch function directly). Catches any drift between client + server that the per-crate tests miss.

## Details

### Approach

- File: `tests/e2e.rs` at the workspace root (or `crates/roboctl/tests/e2e.rs`)
- Crates: `assert_cmd = "2"` (run the built `roboctl` binary), `predicates = "3"` (assert on stdout)
- Setup: same mock sidecar as TASK-031, spawn the daemon, point roboctl at it via `--robot http://...`, run each subcommand, assert exit code 0 and expected stdout substrings.

### Why a separate task

TASK-031 covers the daemon. This covers the **wire format match** between roboctl and the daemon — the whole reason the `robot_agent_api` crate exists. If a DTO field is renamed and only one side updates, this test catches it.

### Files to create/modify

- `tests/e2e.rs` (or `crates/roboctl/tests/e2e.rs`)
- root `Cargo.toml` `[dev-dependencies]` if going workspace-level

## Test Strategy

This task is the test. Verification: `cargo test --test e2e` is green and exercises every subcommand from TASK-021..026.
%% mc-links: [[TASK-027]] [[TASK-031]] %%
