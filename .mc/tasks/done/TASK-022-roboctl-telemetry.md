---
id: TASK-022
aliases:
- TASK-022
title: 'roboctl: telemetry (one-shot + --watch)'
slug: roboctl-telemetry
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



# roboctl: telemetry

## Description

`roboctl telemetry` snapshots once. `roboctl telemetry --watch` polls every Ns and re-renders the table in place. **Polling, not WebSocket** — the WS telemetry stream is dead in production (TASK-034 deferred), so the TS CLI's WS path isn't worth porting.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/telemetry.ts` — TS one-shot + watch. Uses `ora` for spinner.

### Rust implementation

- File: `crates/roboctl/src/commands/telemetry.rs`
- Crates: `indicatif` (spinner), `tokio::time::interval`

```rust
pub async fn run(client: &RobotAgentClient, json: bool, watch: bool) -> anyhow::Result<()> {
    if watch {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let snap = client.get_telemetry(robot_id).await?;
            output::clear_and_print_telemetry(&snap);
        }
    } else {
        let snap = client.get_telemetry(robot_id).await?;
        if json { ... } else { output::print_telemetry(&snap); }
    }
    Ok(())
}
```

Use `crossterm::cursor::MoveTo` to redraw in place. Handle `ctrl-c` cleanly via `tokio::signal::ctrl_c()`.

### Files to create/modify

- `crates/roboctl/src/commands/telemetry.rs`
- `crates/roboctl/Cargo.toml` — add `indicatif`, `crossterm`

## Test Strategy

- `cargo test -p roboctl` — wiremock, one-shot mode, assert output contains CPU/RAM values.
- Manual: `roboctl telemetry --watch` against a running daemon, observe live updates, ctrl-c exits cleanly.
%% mc-links: [[TASK-019]] [[TASK-028]] %%
