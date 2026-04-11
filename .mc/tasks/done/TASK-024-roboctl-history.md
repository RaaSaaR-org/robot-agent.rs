---
id: TASK-024
aliases:
- TASK-024
title: 'roboctl: history (list past commands)'
slug: roboctl-history
status: done
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- roboctl
sprint: ''
depends_on:
- "[[TASK-019]]"
- "[[TASK-028]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: history

## Description

`roboctl history` — list the daemon's recent command history (paginated). Calls `client.get_commands(robot_id)` and renders as a table.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/history.ts`

### Rust implementation

- File: `crates/roboctl/src/commands/history.rs`
- Pagination: support `--limit N` and `--offset M` flags. Daemon endpoint is paginated already (TASK-010 / TASK-011).
- Render: command id, kind, status, started_at, duration. `--json` to dump raw.

### Files to create/modify

- `crates/roboctl/src/commands/history.rs`

## Test Strategy

- `cargo test -p roboctl` — wiremock returns a fixture history, assert the table renders the right rows.
- Manual: against a daemon that has executed commands, `roboctl history --limit 10`.
%% mc-links: [[TASK-019]] [[TASK-028]] %%
