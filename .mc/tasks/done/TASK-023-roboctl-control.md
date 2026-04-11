---
id: TASK-023
aliases:
- TASK-023
title: 'roboctl: control (send commands)'
slug: roboctl-control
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



# roboctl: control

## Description

Send commands to the robot: `move`, `stop`, `gripper open/close`, etc. Mirrors the TS roboctl `control` command set.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/control.ts` — read for the full subcommand set and JSON payload shape per command.

### Rust implementation

- File: `crates/roboctl/src/commands/control.rs`
- Each control verb is a clap subcommand under `Command::Control { ... }`. Builds a `robot_agent_api::types::Command`, sends via `client.post_command`, prints the `CommandResult`.

Subcommands to support (cross-check against TS):
- `move <x> <y> [--zone Z]`
- `stop`
- `gripper open|close`
- `home` (return to home pose)

Reject if response indicates the robot is e-stopped (translate to a non-zero exit code).

### Files to create/modify

- `crates/roboctl/src/commands/control.rs`
- `crates/roboctl/src/cli.rs` — add `Control` subcommand variants

## Test Strategy

- `cargo test -p roboctl` — wiremock, send each control verb, assert the right `Command.kind` is on the wire.
- Manual: `roboctl control move 1.0 2.0 --zone "Workshop"`.
%% mc-links: [[TASK-019]] %%
