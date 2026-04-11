---
id: TASK-028
aliases:
- TASK-028
title: 'roboctl: pretty-print tables, spinners, colors'
slug: roboctl-output-formatting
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
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: output formatting

## Description

Centralized output module — table renderers, color helpers, status badges. Every command imports from here so styling is consistent.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/utils/output.ts` — uses `chalk` (colors), `cli-table3` (tables), `ora` (spinners). Read for the rendered shapes.

### Rust implementation

- File: `crates/roboctl/src/output.rs`
- Crates: `comfy-table = "7"` (tables), `owo-colors = "4"` (colors), `indicatif = "0.17"` (spinners)
- Functions:
  - `print_robot_table(state: &RobotState)`
  - `print_telemetry(snap: &TelemetrySnapshot)`
  - `print_history(rows: &[CommandResult])`
  - `print_safety(safety: &SafetyStatus)`
  - `print_agent_card(card: &AgentCard)`
  - `status_badge(status: OperationalStatus) -> ColoredString`
- Respect `--json` global flag at the call site (the output module only handles pretty mode; JSON is `serde_json::to_string_pretty` directly in commands).
- Detect TTY: if stdout is not a TTY (`atty` or `is-terminal` crate), drop colors. Use `owo-colors`'s `if_supports_color`.

### Files to create/modify

- `crates/roboctl/src/output.rs`
- `crates/roboctl/Cargo.toml` — add the three crates above

## Test Strategy

- `cargo test -p roboctl` — render each helper with a fixture, snapshot-test the output (use `insta` crate, or just `assert!(out.contains("expected substring"))`).
- Manual: visually compare output to TS roboctl on the same daemon.
%% mc-links: [[TASK-019]] %%
