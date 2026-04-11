---
id: TASK-019
aliases:
- TASK-019
title: 'roboctl: clap subcommand skeleton + global flags'
slug: roboctl-clap-skeleton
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
- "[[TASK-002]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: clap skeleton

## Description

Replace the Phase A clap stub with a full subcommand tree matching the TS roboctl. No command logic yet — just the parser, global flags, and `--help` parity. Each subcommand prints "not yet implemented" until its dedicated task lands.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/cli.ts`, `index.ts`, `repl.ts` — read for the full subcommand list, flag set, and help text.
- TS deps: `commander` (Rust eq: `clap`), `chalk` (Rust eq: `owo-colors`).

### Rust implementation

- File: `crates/roboctl/src/main.rs` (replace Phase A stub) and a new `crates/roboctl/src/cli.rs` for the `Cli` + `Command` enums.

```rust
#[derive(Parser)]
#[command(name = "roboctl", version, about)]
pub struct Cli {
    /// Robot agent base URL (default from config)
    #[arg(long, global = true)]
    pub robot: Option<String>,
    /// Output as JSON instead of pretty tables
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    Status,
    Health,
    Telemetry { #[arg(long)] watch: bool },
    Control { /* see TASK-023 */ },
    History,
    Robot { /* see TASK-025 */ },
    Lerobot { /* see TASK-026 */ },
}
```

Resolve robot URL: CLI flag → env `ROBOT_AGENT_URL` → config file (TASK-020) → default `http://localhost:41243`.

`main` constructs `RobotAgentClient` from `robot_agent_api::client` and dispatches.

### Files to create/modify

- `crates/roboctl/src/main.rs` (rewrite)
- `crates/roboctl/src/cli.rs` (new)

## Test Strategy

- `cargo test -p roboctl` — `Cli::try_parse_from(["roboctl", "status"])` succeeds; bad subcommand fails with non-zero exit.
- Manual: `cargo run -p roboctl -- --help` shows all subcommands.
- Compare side-by-side with the TS `roboctl --help` output — feature parity is the goal.
%% mc-links: [[TASK-002]] %%
