---
id: TASK-021
aliases:
- TASK-021
title: 'roboctl: status + health subcommands'
slug: roboctl-status-health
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



# roboctl: status + health

## Description

First two real subcommands. Both call `RobotAgentClient` and pretty-print the result (or emit JSON when `--json`).

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/status.ts`
- `../robot-management-system/robot-agent/cli/src/commands/health.ts`

### Rust implementation

- File: `crates/roboctl/src/commands/status.rs`, `crates/roboctl/src/commands/health.rs`

```rust
pub async fn run(client: &RobotAgentClient, json: bool) -> anyhow::Result<()> {
    let robot = client.get_robot(robot_id).await?;
    if json { println!("{}", serde_json::to_string_pretty(&robot)?); }
    else { output::print_robot_table(&robot); }
    Ok(())
}
```

`output::print_robot_table` lives in TASK-028.

### Files to create/modify

- `crates/roboctl/src/commands/{mod.rs, status.rs, health.rs}`
- `crates/roboctl/src/main.rs` — wire dispatch

## Test Strategy

- `cargo test -p roboctl` — wiremock the daemon, run `status` against it, assert stdout contains expected substrings.
- Manual: against a running daemon, `roboctl status` and `roboctl health`.
%% mc-links: [[TASK-019]] [[TASK-028]] %%
